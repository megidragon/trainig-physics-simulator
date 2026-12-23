use anyhow::{Context, Result, bail, ensure};

use crate::{
    Control, Layer, LayerContext, RigidBackend, RigidInfo, Snapshot, Variation, WorldView,
    WrenchBatch,
};

/// Un conjunto de mundos que avanzan juntos, con su capa base y sus capas opcionales.
///
/// Solo entiende de ticks de duración fija. La velocidad de reproducción y el visor
/// viven fuera, por lo que no pueden alterar el resultado.
pub struct Simulation {
    rigid: Box<dyn RigidBackend>,
    layers: Vec<Box<dyn Layer>>,
    control: Control,
    variation: Variation,
    seed: u64,
    tick: u64,
    wrench: WrenchBatch,
    controls: Vec<f32>,
}

impl Simulation {
    /// Une las partes y deja todos los mundos en el instante cero.
    pub fn new(
        mut rigid: Box<dyn RigidBackend>,
        layers: Vec<Box<dyn Layer>>,
        control: Control,
        variation: Variation,
        seed: u64,
    ) -> Result<Self> {
        let info = rigid.info();
        let controls = vec![0.0; info.worlds * info.actuators.len()];
        let mut wrench = WrenchBatch::default();
        if !layers.is_empty() {
            wrench = WrenchBatch::new(info.worlds, info.bodies.len());
            rigid.track_bodies()?;
        }
        let mut simulation =
            Self { rigid, layers, control, variation, seed, tick: 0, wrench, controls };
        simulation.reset()?;
        Ok(simulation)
    }

    pub fn info(&self) -> &RigidInfo {
        self.rigid.info()
    }

    /// Pasos dados desde el inicio.
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// Segundos simulados.
    pub fn time(&self) -> f64 {
        self.tick as f64 * self.info().dt
    }

    /// Mundos que en algún momento dieron valores inválidos.
    pub fn unstable_worlds(&self) -> usize {
        self.rigid.unstable_worlds()
    }

    /// Vuelve al instante cero, con la misma semilla.
    pub fn reset(&mut self) -> Result<()> {
        self.tick = 0;
        for layer in &mut self.layers {
            layer.reset();
        }
        self.rigid.reset(self.seed, self.variation)
    }

    /// Avanza `ticks` pasos. El resultado no depende de cómo se repartan las llamadas.
    pub fn advance(&mut self, ticks: u32) -> Result<()> {
        let dt = self.info().dt;
        let interval = self.control.interval(dt);
        let mut left = ticks;
        while left > 0 {
            // Sin capas, el motor avanza de una vez hasta el próximo cambio de control.
            let mut chunk = if self.layers.is_empty() { left } else { 1 };
            if let Some(every) = interval {
                let elapsed = self.tick % every;
                if elapsed == 0 {
                    self.control.fill(self.tick, self.seed, self.rigid.info(), &mut self.controls);
                    self.rigid.set_controls(&self.controls);
                }
                chunk = chunk.min((every - elapsed).min(u32::MAX as u64) as u32);
            }
            if !self.layers.is_empty() {
                self.wrench.clear();
                let ctx = LayerContext {
                    tick: self.tick,
                    dt,
                    seed: self.seed,
                    info: self.rigid.info(),
                    bodies: self.rigid.bodies(),
                };
                for layer in &mut self.layers {
                    layer.step(&ctx, &mut self.wrench);
                }
                self.rigid.set_wrenches(&self.wrench);
            }
            self.rigid.step(chunk)?;
            self.tick += chunk as u64;
            left -= chunk;
        }
        Ok(())
    }

    /// Extrae un mundo para dibujarlo y medirlo. No altera la simulación.
    pub fn view(&mut self, world: usize, out: &mut WorldView) {
        self.rigid.view(world, out);
    }

    /// Guarda todo lo necesario para continuar como si no se hubiera parado.
    pub fn save(&self, meta: String) -> Snapshot {
        let rigid = self.rigid.save().iter().flat_map(|v| v.to_le_bytes()).collect();
        let mut sections =
            vec![("modelo".to_owned(), self.rigid.model_blob()), ("base".to_owned(), rigid)];
        for layer in &self.layers {
            sections.push((format!("capa.{}", layer.name()), layer.save()));
        }
        Snapshot { tick: self.tick, seed: self.seed, dt: self.info().dt, meta, sections }
    }

    /// Vuelve a un estado guardado por una simulación con el mismo modelo y capas.
    ///
    /// Comprueba todo antes de modificar nada: si falla, la simulación sigue intacta.
    pub fn restore(&mut self, snapshot: &Snapshot) -> Result<()> {
        ensure!(
            snapshot.section("modelo")? == self.rigid.model_blob(),
            "el estado pertenece a otro modelo, o el modelo cambió"
        );
        for (name, _) in &snapshot.sections {
            let known = name == "modelo"
                || name == "base"
                || self.layers.iter().any(|l| *name == format!("capa.{}", l.name()));
            if !known {
                bail!("el estado usa {name}, que no está activa en esta simulación");
            }
        }
        let states = self
            .layers
            .iter()
            .map(|l| snapshot.section(&format!("capa.{}", l.name())))
            .collect::<Result<Vec<_>>>()
            .context("el estado no incluye todas las capas activas")?;
        let rigid = snapshot.section("base")?;
        ensure!(rigid.len() % 8 == 0, "sección base truncada");
        let rigid: Vec<f64> = rigid.as_chunks().0.iter().map(|b| f64::from_le_bytes(*b)).collect();

        self.rigid.restore(&rigid)?;
        for (layer, state) in self.layers.iter_mut().zip(states) {
            layer.restore(state)?;
        }
        self.tick = snapshot.tick;
        self.seed = snapshot.seed;
        Ok(())
    }
}
