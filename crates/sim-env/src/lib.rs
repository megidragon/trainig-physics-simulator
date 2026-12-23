//! Episodios por mundo. La política y la función de recompensa reciben el lote entero.

use anyhow::{Context, Result, ensure};
use sim_core::{
    Channel, JointKind, Layer, LayerContext, RigidBackend, RigidInfo, Variation, WrenchBatch,
};
use sim_lab::{Catalog, Experiment};
use sim_rigid::{Model, Mujoco};

pub struct Environment {
    rigid: Mujoco,
    layers: Vec<Box<dyn Layer>>,
    wrench: WrenchBatch,
    variation: Variation,
    seed: u64,
    tick: u64,
    ticks: u32,
    limit: u64,
    ages: Vec<u64>,
    episodes: Vec<u64>,
    reads: Vec<Channel>,
    width: usize,
    pending: bool,
}

/// Resultado de una transición. La observación final se lee antes de llamar a finish.
pub struct Outcome {
    pub rewards: Vec<f32>,
    pub terminated: Vec<bool>,
    pub truncated: Vec<bool>,
}

impl Environment {
    /// Los factores multiplican los valores del XML. Sin factores se usa el modelo original.
    pub fn new(
        mut e: Experiment,
        names: &[String],
        ticks: u32,
        limit: u64,
        mass: Option<Vec<f64>>,
        friction: Option<Vec<f64>>,
    ) -> Result<Self> {
        let catalog = Catalog::builtin();
        e.complete(&catalog)?;
        ensure!(ticks > 0 && limit > 0, "los ticks y el límite deben ser positivos");
        ensure!(!names.is_empty(), "hace falta al menos un canal");
        ensure!(e.agrega.is_empty(), "el entrenador necesita una escena en un solo modelo");
        let mut model = Model::from_file(&e.modelo)?;
        if let Some(dt) = e.paso {
            model.set_timestep(dt)?;
        }
        let n = e.mundos;
        let mut rigid = Mujoco::new(model, n, e.hilos, e.pose.as_deref())?;
        if mass.is_some() || friction.is_some() {
            rigid = rigid.with_physics(
                &mass.unwrap_or_else(|| vec![1.; n]),
                &friction.unwrap_or_else(|| vec![1.; n]),
            )?;
        }
        let info = rigid.info();
        let reads = names.iter().map(|name| info.channel(name)).collect::<Result<Vec<_>>>()?;
        let width = reads.iter().map(|c| c.len).sum();
        let mut variation = Variation {
            position: e.variacion.posicion,
            velocity: e.variacion.velocidad,
            objects: vec![],
        };
        for (name, reach) in e.variacion.objetos {
            let index = info
                .joints
                .iter()
                .position(|j| j.kind == JointKind::Free && info.bodies[j.body].name == name)
                .with_context(|| format!("{name} no es un cuerpo suelto"))?;
            variation.objects.push((index, reach));
        }
        let mut layers = Vec::new();
        for (name, config) in e.capas {
            layers.push(catalog.layer(config.kind(&name))?.build(&config.valores, info)?);
        }
        let wrench = WrenchBatch::new(n, info.bodies.len());
        if !layers.is_empty() {
            rigid.track_bodies()?;
        }
        rigid.reset(e.semilla, &variation)?;
        Ok(Self {
            rigid,
            layers,
            wrench,
            variation,
            seed: e.semilla,
            tick: 0,
            ticks,
            limit,
            ages: vec![0; n],
            episodes: vec![0; n],
            reads,
            width,
            pending: false,
        })
    }

    pub fn info(&self) -> &RigidInfo {
        self.rigid.info()
    }
    pub fn episodes(&self) -> &[u64] {
        &self.episodes
    }

    pub fn observe(&mut self) -> Result<Vec<f32>> {
        let mut rows = vec![0.; self.width * self.ages.len()];
        self.rigid.read(&self.reads, &mut rows)?;
        Ok(rows)
    }

    /// Recupera la situación inicial, incluso si falló la evaluación en Python.
    pub fn reset(&mut self) -> Result<Vec<f32>> {
        self.rigid.reset(self.seed, &self.variation)?;
        for layer in &mut self.layers {
            layer.reset();
        }
        self.ages.fill(0);
        self.episodes.fill(0);
        self.tick = 0;
        self.pending = false;
        self.observe()
    }

    /// Devuelve la observación previa al reinicio para calcular la recompensa.
    pub fn advance(&mut self, commands: &[f32]) -> Result<Vec<f32>> {
        ensure!(!self.pending, "falta evaluar el paso anterior o reiniciar");
        ensure!(
            commands.len() == self.ages.len() * self.info().actuators.len()
                && commands.iter().all(|v| v.is_finite()),
            "órdenes inválidas"
        );
        self.pending = true;
        self.rigid.set_controls(commands);
        if self.layers.is_empty() {
            self.rigid.step(self.ticks)?;
            self.tick += u64::from(self.ticks);
        } else {
            for _ in 0..self.ticks {
                self.wrench.clear();
                let info = self.rigid.info();
                let ctx = LayerContext {
                    tick: self.tick,
                    dt: info.dt,
                    seed: self.seed,
                    info,
                    bodies: self.rigid.bodies(),
                };
                for layer in &mut self.layers {
                    layer.step(&ctx, &mut self.wrench)?;
                }
                self.rigid.set_wrenches(&self.wrench);
                self.rigid.step(1)?;
                self.tick += 1;
            }
        }
        ensure!(self.rigid.unstable_worlds() == 0, "simulación inestable, reinicia el lote");
        self.observe()
    }

    /// Un fracaso al alcanzar el límite sigue siendo un fracaso. Solo se corta
    /// por tiempo si la transición permite seguir estimando el valor futuro.
    pub fn finish(&mut self, rewards: Vec<f32>, terminated: Vec<bool>) -> Result<Outcome> {
        ensure!(self.pending, "falta avanzar el lote");
        let n = self.ages.len();
        ensure!(
            rewards.len() == n && rewards.iter().all(|r| r.is_finite()) && terminated.len() == n,
            "se necesita una recompensa finita y una señal de fin por mundo"
        );
        let mut truncated = vec![false; n];
        let mut starts = Vec::new();
        for i in 0..n {
            self.ages[i] += 1;
            truncated[i] = !terminated[i] && self.ages[i] >= self.limit;
            if terminated[i] || truncated[i] {
                self.ages[i] = 0;
                self.episodes[i] += 1;
                starts.push((i, self.episodes[i]));
            }
        }
        if !starts.is_empty() {
            self.rigid.restart(&starts, self.seed, &self.variation)?;
            for (i, _) in starts {
                for layer in &mut self.layers {
                    layer.restart(i);
                }
            }
        }
        self.pending = false;
        Ok(Outcome { rewards, terminated, truncated })
    }
}
