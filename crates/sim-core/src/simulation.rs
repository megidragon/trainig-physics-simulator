use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};

use crate::{
    Attempts, Channel, ControlContext, Controller, Layer, LayerContext, Meters, Quantity,
    Readiness, Repeat, RigidBackend, RigidInfo, Snapshot, Variation, WorldView, WrenchBatch,
};

/// Un conjunto de mundos que avanzan juntos, con su capa base y sus capas opcionales.
///
/// Solo entiende de ticks de duración fija. La velocidad de reproducción y el visor
/// viven fuera, por lo que no pueden alterar el resultado.
pub struct Simulation {
    rigid: Box<dyn RigidBackend>,
    layers: Vec<(String, Box<dyn Layer>)>,
    meters: Meters,
    /// Lo que leen todos los medidores.
    meter_reads: Vec<Channel>,
    /// La del motor, con las medidas.
    info: RigidInfo,
    control: Box<dyn Controller>,
    attempts: Option<Attempts>,
    variation: Variation,
    seed: u64,
    tick: u64,
    wrench: WrenchBatch,
    controls: Vec<f32>,
    /// Lo que pidió leer el control.
    inputs: Vec<f32>,
    finished: bool,
}

impl Simulation {
    /// Une las partes y deja todos los mundos en el instante cero.
    ///
    /// Cada capa lleva un nombre propio, que identifica su estado en los archivos
    /// guardados. Se calculan en el orden recibido. El control puede leer las medidas como
    /// un canal más.
    pub fn new(
        mut rigid: Box<dyn RigidBackend>,
        layers: Vec<(String, Box<dyn Layer>)>,
        meters: Meters,
        control: Box<dyn Controller>,
        variation: Variation,
        seed: u64,
    ) -> Result<Self> {
        let info = rigid.info().with_meters(&meters);
        let controls = vec![0.0; info.worlds * info.actuators.len()];
        let mut wrench = WrenchBatch::default();
        if !layers.is_empty() {
            wrench = WrenchBatch::new(info.worlds, info.bodies.len());
            rigid.track_bodies()?;
        }
        let width: usize = control.reads().iter().map(|channel| channel.len).sum();
        let inputs = vec![0.0; info.worlds * width];
        let meter_reads = meters.iter().flat_map(|(_, meter)| meter.reads()).copied().collect();
        let mut simulation = Self {
            rigid,
            layers,
            meters,
            meter_reads,
            info,
            control,
            attempts: None,
            variation,
            seed,
            tick: 0,
            wrench,
            controls,
            inputs,
            finished: false,
        };
        simulation.reset()?;
        Ok(simulation)
    }

    /// Hace que cada mundo repita la tarea, desde el instante cero.
    pub fn repeating(mut self, repeat: Repeat) -> Result<Self> {
        self.attempts = Some(Attempts::new(repeat, self.info.worlds));
        self.reset()?;
        Ok(self)
    }

    /// Los intentos, si la tarea se repite.
    pub fn attempts(&self) -> Option<&Attempts> {
        self.attempts.as_ref()
    }

    pub fn info(&self) -> &RigidInfo {
        &self.info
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
        self.finished = false;
        for (_, layer) in &mut self.layers {
            layer.reset();
        }
        self.control.reset();
        if let Some(attempts) = &mut self.attempts {
            attempts.reset();
        }
        self.rigid.reset(self.seed, &self.variation)
    }

    /// Avanza `ticks` pasos. El resultado no depende de cómo se repartan las llamadas.
    pub fn advance(&mut self, ticks: u32) -> Result<()> {
        let done = self.run(ticks, Duration::MAX)?;
        ensure!(done == ticks, "la grabación termina en el tick {}", self.tick);
        Ok(())
    }

    /// Avanza hasta `ticks` pasos y devuelve cuántos dio. Se detiene antes si hay que
    /// esperar al control más de `patience` en total, o si no tiene más que decidir.
    pub fn run(&mut self, ticks: u32, mut patience: Duration) -> Result<u32> {
        self.finished = false;
        let dt = self.info().dt;
        let interval = self.control.interval();
        let mut left = ticks;
        while left > 0 {
            // Sin capas, el motor avanza de una vez hasta el próximo cambio de control.
            let mut chunk = if self.layers.is_empty() { left } else { 1 };
            // Los intentos se revisan junto con cada decisión. Sin ellas, cada 20 ms.
            let alone = || self.attempts.as_ref().map(|_| ((0.02 / dt).round() as u64).max(1));
            if let Some(every) = interval.or_else(alone) {
                let elapsed = self.tick % every;
                if elapsed == 0 && interval.is_none() {
                    self.start_attempts()?;
                } else if elapsed == 0 {
                    let start = Instant::now();
                    let ready = self.control.wait(self.tick, patience).context("en el control")?;
                    patience = patience.saturating_sub(start.elapsed());
                    match ready {
                        Readiness::Ready => {}
                        Readiness::Waiting => break,
                        Readiness::Finished => {
                            self.finished = true;
                            break;
                        }
                    }
                    let measured = self.start_attempts()?;
                    self.sense(measured)?;
                    self.controls.fill(0.0);
                    let ctx = ControlContext {
                        tick: self.tick,
                        seed: self.seed,
                        info: &self.info,
                        inputs: &self.inputs,
                    };
                    self.control.decide(&ctx, &mut self.controls).context("en el control")?;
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
                    info: &self.info,
                    bodies: self.rigid.bodies(),
                };
                for (name, layer) in &mut self.layers {
                    layer
                        .step(&ctx, &mut self.wrench)
                        .with_context(|| format!("en la capa {name}"))?;
                }
                self.rigid.set_wrenches(&self.wrench);
            }
            self.rigid.step(chunk)?;
            self.tick += chunk as u64;
            left -= chunk;
        }
        Ok(ticks - left)
    }

    /// Vuelve a empezar en los mundos cuyo intento terminó. Devuelve las medidas de este
    /// instante, si las tomó y siguen valiendo.
    fn start_attempts(&mut self) -> Result<Option<Vec<f32>>> {
        if self.attempts.is_none() {
            return Ok(None);
        }
        let measured = self.measure()?;
        let attempts = self.attempts.as_mut().expect("se acaba de comprobar");
        let starts = attempts.check(self.tick, &measured);
        if starts.is_empty() {
            return Ok(Some(measured));
        }
        self.rigid.restart(&starts, self.seed, &self.variation)?;
        for &(world, _) in &starts {
            for (_, layer) in &mut self.layers {
                layer.restart(world);
            }
            self.control.restart(world);
        }
        Ok(None)
    }

    /// Lee lo que pidió el control. `measured` son las medidas, si ya se tomaron.
    fn sense(&mut self, measured: Option<Vec<f32>>) -> Result<()> {
        let reads = self.control.reads();
        if reads.is_empty() {
            return Ok(());
        }
        let is_measure = |channel: &Channel| channel.quantity == Quantity::Measure;
        if !reads.iter().any(is_measure) {
            return self.rigid.read(reads, &mut self.inputs);
        }
        // El motor no conoce las medidas: se leen aparte y se ponen en su lugar.
        let physical: Vec<_> = reads.iter().filter(|c| !is_measure(c)).copied().collect();
        let width: usize = physical.iter().map(|channel| channel.len).sum();
        let mut values = vec![0.0; self.info.worlds * width];
        self.rigid.read(&physical, &mut values)?;
        let measured = measured.map_or_else(|| self.measure(), Ok)?;
        let (mut values, mut inputs) = (values.as_slice(), self.inputs.as_mut_slice());
        for world in measured.chunks_exact(self.info.measures.len()) {
            for channel in self.control.reads() {
                let (place, rest) = inputs.split_at_mut(channel.len);
                inputs = rest;
                if is_measure(channel) {
                    place[0] = world[channel.index];
                } else {
                    let (value, rest) = values.split_at(channel.len);
                    place.copy_from_slice(value);
                    values = rest;
                }
            }
        }
        Ok(())
    }

    /// Lo que dicen los medidores ahora: una fila por mundo, en el orden de
    /// [`RigidInfo::measures`]. No altera la simulación.
    pub fn measure(&mut self) -> Result<Vec<f32>> {
        let (worlds, count) = (self.info.worlds, self.info.measures.len());
        let mut out = vec![0.0; worlds * count];
        if count == 0 {
            return Ok(out);
        }
        let width: usize = self.meter_reads.iter().map(|channel| channel.len).sum();
        let mut inputs = vec![0.0; worlds * width];
        self.rigid.read(&self.meter_reads, &mut inputs)?;
        for world in 0..worlds {
            let mut inputs = &inputs[world * width..][..width];
            let mut out = &mut out[world * count..][..count];
            for (_, meter) in &self.meters {
                let len = meter.reads().iter().map(|channel| channel.len).sum();
                let (own, rest) = inputs.split_at(len);
                let (place, others) = out.split_at_mut(meter.measures().len());
                meter.measure(own, place);
                (inputs, out) = (rest, others);
            }
        }
        Ok(out)
    }

    /// Si la última llamada a [`run`](Self::run) se detuvo porque el control terminó.
    pub fn finished(&self) -> bool {
        self.finished
    }

    /// Cómo va el control, si tiene algo que contar.
    pub fn control_status(&self) -> Option<String> {
        self.control.status()
    }

    /// Avisa al control de que se va a guardar un estado con ese nombre.
    pub fn checkpoint(&mut self, name: &str) -> Option<String> {
        self.control.checkpoint(name)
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
        for (name, layer) in &self.layers {
            sections.push((format!("capa.{name}"), layer.save()));
        }
        let control = self.control.save();
        if !control.is_empty() {
            sections.push(("control".to_owned(), control));
        }
        if let Some(attempts) = &self.attempts {
            sections.push(("intentos".to_owned(), attempts.save()));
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
                || name == "control"
                || (name == "intentos" && self.attempts.is_some())
                || self.layers.iter().any(|(layer, _)| *name == format!("capa.{layer}"));
            if !known {
                bail!("el estado usa {name}, que no está activa en esta simulación");
            }
        }
        let states = self
            .layers
            .iter()
            .map(|(name, _)| snapshot.section(&format!("capa.{name}")))
            .collect::<Result<Vec<_>>>()
            .context("el estado no incluye todas las capas activas")?;
        let rigid = snapshot.section("base")?;
        ensure!(rigid.len() % 8 == 0, "sección base truncada");
        let rigid: Vec<f64> = rigid.as_chunks().0.iter().map(|b| f64::from_le_bytes(*b)).collect();

        let control = snapshot.section("control").unwrap_or_default();
        let attempts = match &self.attempts {
            Some(attempts) => Some(attempts.decode(snapshot.section("intentos")?)?),
            None => None,
        };
        let base_before = self.rigid.save();
        let before: Vec<_> = self.layers.iter().map(|(_, layer)| layer.save()).collect();
        // El control va al final porque es el único que no siempre podría deshacerse: puede
        // depender de otro programa.
        self.rigid.restore(&rigid)?;
        let restored = self
            .layers
            .iter_mut()
            .zip(states)
            .try_for_each(|((name, layer), state)| {
                layer.restore(state).with_context(|| format!("en la capa {name}"))
            })
            .and_then(|()| self.control.restore(control).context("en el control"));
        if let Err(error) = restored {
            self.rigid.restore(&base_before)?;
            for ((_, layer), state) in self.layers.iter_mut().zip(&before) {
                layer.restore(state).context("al deshacer la carga")?;
            }
            return Err(error);
        }
        self.finished = false;
        self.attempts = attempts;
        self.tick = snapshot.tick;
        self.seed = snapshot.seed;
        Ok(())
    }
}
