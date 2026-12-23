//! El lote de mundos tal como lo ve Python, sin nada propio de Python.

use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use anyhow::{Context, Result, ensure};
use sim_core::{
    Channel, ControlContext, Controller, Kind, Measure, Meter, Quantity, RigidInfo, Simulation,
    Spec,
};
use sim_lab::{Catalog, ControlConfig, Experiment, LayerConfig, Library, StateStore};

/// Piezas que se agregan al experimento. El guion inicial evita que coincidan con las suyas.
const CONTROL: &str = "-python";
const SENSES: &str = "-reads";
/// Un medidor tiene que entregar algo. No significa nada, y no se muestra.
const UNUSED: &str = "leido";

/// Los módulos instalados. La misma carpeta que usan el panel y la consola.
const MODULES: &str = "modulos";

/// Lo que se puede cambiar de un experimento al abrirlo.
pub struct Options {
    pub worlds: Option<usize>,
    pub seed: Option<u64>,
    pub threads: Option<usize>,
    /// Pasos de física por cada orden.
    pub ticks: u32,
}

/// Lee un experimento, también el de un módulo instalado, con los cambios pedidos.
pub fn load(path: &Path, options: &Options) -> Result<(Catalog, Experiment)> {
    let mut catalog = Catalog::builtin();
    // Como la consola: también sirven los experimentos de los módulos instalados.
    let (library, problems) = Library::open(MODULES);
    catalog.set_library(library);
    let module = path.to_str().and_then(|text| catalog.library().experiment(text));
    let path = module.filter(|_| !path.exists()).unwrap_or_else(|| Ok(path.to_owned()));
    let loaded = path.and_then(|path| Experiment::load(&path, &catalog));
    let mut experiment = match problems.is_empty() {
        true => loaded?,
        false => loaded.with_context(|| {
            format!("hay módulos que no se pudieron leer ({})", problems.join("; "))
        })?,
    };
    experiment.mundos = options.worlds.unwrap_or(experiment.mundos);
    experiment.semilla = options.seed.unwrap_or(experiment.semilla);
    experiment.hilos = options.threads.unwrap_or(experiment.hilos);
    Ok((catalog, experiment))
}

/// Todos los mundos de un experimento, movidos desde fuera.
pub struct Batch {
    simulation: Simulation,
    /// Sin el control ni los intentos originales. Es el que acompaña a los estados guardados.
    experiment: Experiment,
    commands: Commands,
    inbox: Arc<Mutex<Inbox>>,
    ticks: u32,
    /// Dónde queda cada canal pedido en la fila de su mundo.
    pub columns: Vec<(String, Range<usize>)>,
    pub width: usize,
    /// Columnas que son medidas del experimento, y cuál es cada una.
    measures: Vec<(usize, usize)>,
}

/// Últimas órdenes recibidas. Hasta la primera, los motores quedan como los deja el modelo.
type Commands = Arc<Mutex<Option<Vec<f32>>>>;

/// Donde el medidor deja las filas de todos los mundos.
#[derive(Default)]
struct Inbox {
    rows: Vec<f32>,
    /// Columnas que no lee el motor. Quedan en cero, y se completan después.
    gaps: Vec<usize>,
}

impl Batch {
    /// Sin `reads`, se lee todo lo que ofrece la escena.
    pub fn open(path: &Path, reads: Option<Vec<String>>, options: Options) -> Result<Self> {
        ensure!(options.ticks > 0, "hace falta avanzar al menos un tick por orden");
        let (mut catalog, mut experiment) = load(path, &options)?;
        experiment.control = ControlConfig::default();
        // Volver a empezar sin avisarle a quien aprende le mezclaría dos intentos.
        experiment.intentos = None;

        let (commands, inbox) = (Commands::default(), Arc::<Mutex<Inbox>>::default());
        catalog.add_control(control(commands.clone(), options.ticks)?)?;
        catalog.add_meter(meter(reads.clone(), inbox.clone())?)?;
        let mut driven = experiment.clone();
        driven.control.tipo = CONTROL.into();
        driven.medidas.insert(SENSES.into(), LayerConfig::default());
        let simulation = driven.build(&catalog)?;

        // La escena como la ve quien la usa: sin la medida que se agregó acá.
        let mut info = simulation.info().clone();
        let unused = format!("medida/{SENSES}/{UNUSED}");
        let own = info.measures.iter().position(|measure| measure.channel == unused);
        let own = own.context("falta el medidor que lee los sentidos")?;
        info.measures.remove(own);
        let names = reads.unwrap_or_else(|| info.channels().into_iter().map(|c| c.name).collect());
        let (mut columns, mut measures, mut width) = (Vec::new(), Vec::new(), 0);
        for name in names {
            let channel = info.channel(&name)?;
            if channel.quantity == Quantity::Measure {
                measures.push((width, channel.index + usize::from(channel.index >= own)));
            }
            columns.push((name, width..width + channel.len));
            width += channel.len;
        }
        lock(&inbox).gaps = measures.iter().map(|(column, _)| *column).collect();
        let ticks = options.ticks;
        Ok(Self { simulation, experiment, commands, inbox, ticks, columns, width, measures })
    }

    pub fn info(&self) -> &RigidInfo {
        self.simulation.info()
    }

    pub fn tick(&self) -> u64 {
        self.simulation.tick()
    }

    pub fn unstable_worlds(&self) -> usize {
        self.simulation.unstable_worlds()
    }

    /// Reemplaza las órdenes: `mundos × motores`, por filas. Si no sirven, no cambia nada.
    pub fn command<'a>(&mut self, values: impl Iterator<Item = &'a f32> + Clone) -> Result<()> {
        let info = self.simulation.info();
        let motors = info.actuators.len();
        if let Some(i) = values.clone().position(|value| !value.is_finite()) {
            let name = &info.actuators[i % motors].name;
            anyhow::bail!("la orden de motor/{name} en el mundo {} no es finita", i / motors);
        }
        let mut commands = lock(&self.commands);
        let commands = commands.get_or_insert_default();
        commands.clear();
        commands.extend(values);
        Ok(())
    }

    /// Avanza todos los mundos con las órdenes vigentes.
    pub fn step(&mut self) -> Result<()> {
        self.simulation.advance(self.ticks)
    }

    /// Lo que siente cada mundo ahora: `mundos × width`, por filas.
    pub fn sense(&mut self) -> Result<Vec<f32>> {
        if self.width == 0 {
            return Ok(Vec::new());
        }
        let info = self.simulation.info();
        let (worlds, count) = (info.worlds, info.measures.len());
        lock(&self.inbox).rows = Vec::with_capacity(worlds * self.width);
        let measured = self.simulation.measure()?;
        let mut rows = std::mem::take(&mut lock(&self.inbox).rows);
        if !self.measures.is_empty() {
            for (row, measured) in rows.chunks_exact_mut(self.width).zip(measured.chunks(count)) {
                for &(column, index) in &self.measures {
                    row[column] = measured[index];
                }
            }
        }
        Ok(rows)
    }

    /// Guarda un estado que el panel y la consola pueden abrir.
    pub fn save(&mut self, name: &str, folder: PathBuf) -> Result<PathBuf> {
        let saved = StateStore::new(folder).save(name, &self.experiment, &mut self.simulation)?;
        Ok(saved.path)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn spec(id: &str, name: &str) -> Spec {
    Spec { id: id.into(), name: name.into(), help: String::new(), params: Vec::new() }
}

fn control(commands: Commands, ticks: u32) -> Result<Kind<dyn Controller>> {
    Kind::new(spec(CONTROL, "Python"), move |_, _| -> Result<Box<dyn Controller>> {
        Ok(Box::new(Remote { commands: commands.clone(), interval: ticks.into() }))
    })
}

/// Entrega a los motores lo que se ordenó desde fuera.
struct Remote {
    commands: Commands,
    interval: u64,
}

impl Controller for Remote {
    fn interval(&self) -> Option<u64> {
        let commands = lock(&self.commands);
        commands.is_some().then_some(self.interval)
    }

    fn decide(&mut self, _: &ControlContext, commands: &mut [f32]) -> Result<()> {
        let ordered = lock(&self.commands);
        commands.copy_from_slice(ordered.as_ref().context("todavía no hay órdenes")?);
        Ok(())
    }
}

fn meter(names: Option<Vec<String>>, inbox: Arc<Mutex<Inbox>>) -> Result<Kind<dyn Meter>> {
    Kind::new(spec(SENSES, "Sentidos"), move |_, info| -> Result<Box<dyn Meter>> {
        let reads: Vec<Channel> = match &names {
            None => info.channels().into_iter().map(|c| c.channel).collect(),
            Some(names) => names
                .iter()
                // Las medidas no las conoce el motor.
                .filter(|name| !name.starts_with("medida/"))
                .map(|name| info.channel(name))
                .collect::<Result<_>>()?,
        };
        let own = Measure { id: UNUSED.into(), name: "".into(), unit: "", flag: false };
        Ok(Box::new(Senses { reads, measures: [own], inbox: inbox.clone() }))
    })
}

/// Junta los canales de todos los mundos en un único arreglo, que después adopta NumPy.
///
/// El núcleo no permite leer canales sueltos, y entregarlos como medidas obliga a copiarlos
/// dos veces: con muchos sentidos, eso solo ya superaba el 5 % de un paso. Cuenta con que
/// [`Simulation::measure`] recorre los mundos en orden, y las pruebas lo vigilan. Ver
/// `docs/investigacion/03-aprendizaje.md`.
struct Senses {
    reads: Vec<Channel>,
    measures: [Measure; 1],
    inbox: Arc<Mutex<Inbox>>,
}

impl Meter for Senses {
    fn reads(&self) -> &[Channel] {
        &self.reads
    }

    fn measures(&self) -> &[Measure] {
        &self.measures
    }

    fn measure(&self, inputs: &[f32], _: &mut [f32]) {
        let Inbox { rows, gaps } = &mut *lock(&self.inbox);
        let (start, mut left) = (rows.len(), inputs);
        for gap in gaps {
            let (before, after) = left.split_at(start + *gap - rows.len());
            rows.extend_from_slice(before);
            rows.push(0.0);
            left = after;
        }
        rows.extend_from_slice(left);
    }
}
