//! Mirar una simulación que mueve otro programa.
//!
//! Quien simula deja en un archivo, unas treinta veces por segundo, el experimento y dónde está
//! cada cosa. Quien mira solo lee ese archivo: no se conecta con nadie, así que no puede frenar
//! la simulación ni cambiarla.

use std::{
    fs::{File, OpenOptions},
    io::{Seek, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sim_core::{Current, Segment, Simulation, Tally, WorldView};

use crate::{Experiment, Progress};

const EXTENSION: &str = "envivo";
/// Cada cuánto se muestra, en tiempo real.
const PERIOD: Duration = Duration::from_millis(33);
/// Una sin novedades durante este tiempo ya no está en marcha.
const FRESH: Duration = Duration::from_secs(60);

/// Cómo van los intentos de una tarea.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Attempts {
    terminados: u64,
    logrados: u64,
    recientes: usize,
    recientes_logrados: usize,
    actual: Current,
}

/// Lo que se ve de una simulación en un instante.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Frame {
    /// Milisegundos desde 1970. Distingue un cuadro del siguiente.
    pub hora: u64,
    pub experimento: Experiment,
    pub tick: u64,
    pub tiempo: f64,
    pub control: Option<String>,
    pub inestables: usize,
    /// De cada medida: su valor en el primer mundo, y en cuántos es mayor que cero.
    pub medidas: Vec<(f32, usize)>,
    intentos: Option<Attempts>,
    posiciones: Vec<[f32; 3]>,
    rotaciones: Vec<[f32; 9]>,
    tendones: Vec<(usize, [[f32; 3]; 2])>,
    centro: [f64; 3],
    velocidad: [f64; 3],
    potencial: f64,
    cinetica: f64,
    contactos: usize,
}

impl Frame {
    fn take(experiment: &Experiment, simulation: &mut Simulation) -> Result<Self> {
        let mut view = WorldView::default();
        simulation.view(0, &mut view);
        let count = simulation.info().measures.len();
        let values = if count > 0 { simulation.measure()? } else { Vec::new() };
        let above = |i| values.iter().skip(i).step_by(count).filter(|v| **v > 0.0).count();
        Ok(Self {
            hora: now(),
            experimento: experiment.clone(),
            tick: simulation.tick(),
            tiempo: simulation.time(),
            control: simulation.control_status(),
            inestables: simulation.unstable_worlds(),
            medidas: (0..count).map(|i| (values[i], above(i))).collect(),
            intentos: simulation.attempts().map(|attempts| {
                let Tally { finished, achieved, recent, recent_achieved } = attempts.tally();
                Attempts {
                    terminados: finished,
                    logrados: achieved,
                    recientes: recent,
                    recientes_logrados: recent_achieved,
                    actual: attempts.current(0),
                }
            }),
            posiciones: view.positions,
            rotaciones: view.rotations,
            tendones: view.tendons.iter().map(|s| (s.tendon, s.ends)).collect(),
            centro: view.com,
            velocidad: view.velocity,
            potencial: view.potential_energy,
            cinetica: view.kinetic_energy,
            contactos: view.contacts,
        })
    }

    /// Lo último que se mostró. Nada, si justo se está escribiendo.
    pub fn read(path: &Path) -> Option<Self> {
        let bytes = std::fs::read(path).ok()?;
        let end = bytes.iter().position(|b| *b == b'\n')?;
        let mut head = std::str::from_utf8(&bytes[..end]).ok()?.split(' ');
        let (length, sum) = (head.next()?.parse::<usize>().ok()?, head.next()?);
        let text = bytes.get(end + 1..)?.get(..length)?;
        (sum == checksum(text)).then(|| serde_json::from_slice(text).ok())?
    }

    fn is_fresh(&self) -> bool {
        now().saturating_sub(self.hora) < FRESH.as_millis() as u64
    }

    pub fn attempts(&self) -> Option<Progress> {
        let attempts = self.intentos?;
        let tally = Tally {
            finished: attempts.terminados,
            achieved: attempts.logrados,
            recent: attempts.recientes,
            recent_achieved: attempts.recientes_logrados,
        };
        Some(Progress { tally, current: attempts.actual })
    }

    pub fn into_view(self) -> WorldView {
        let segment = |(tendon, ends)| Segment { tendon, ends };
        WorldView {
            world: 0,
            positions: self.posiciones,
            rotations: self.rotaciones,
            tendons: self.tendones.into_iter().map(segment).collect(),
            com: self.centro,
            velocity: self.velocidad,
            potential_energy: self.potencial,
            kinetic_energy: self.cinetica,
            contacts: self.contactos,
        }
    }
}

/// Deja que otro programa vea una simulación.
pub struct Broadcast {
    file: File,
    experiment: Experiment,
    /// Cuándo se mostró por última vez, y cuánto tardó.
    shown: Option<(Instant, Duration)>,
}

impl Broadcast {
    /// Con el mismo nombre, sigue donde mostraba la anterior: quien la miraba ve esta.
    pub fn new(folder: &Path, name: &str, experiment: &Experiment) -> Result<Self> {
        let plain = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_');
        ensure!(
            !name.is_empty() && name.chars().all(plain),
            "{name:?} no sirve de nombre: solo letras, números y guiones"
        );
        // Quien mire puede estar en otra carpeta.
        let mut experiment = experiment.clone();
        let added = experiment.agrega.iter_mut().map(|added| &mut added.modelo);
        for path in std::iter::once(&mut experiment.modelo).chain(added) {
            *path = std::path::absolute(&path)?;
        }
        std::fs::create_dir_all(folder)
            .with_context(|| format!("no se pudo crear {}", folder.display()))?;
        let path = folder.join(format!("{name}.{EXTENSION}"));
        let file = OpenOptions::new().write(true).create(true).truncate(false).open(&path);
        let file = file.with_context(|| format!("no se pudo escribir {}", path.display()))?;
        Ok(Self { file, experiment, shown: None })
    }

    /// Cada cuánto conviene llamar a [`show`](Self::show).
    pub const PERIOD: Duration = PERIOD;

    /// Muestra cómo está ahora, si ya toca. En una escena enorme se espacia, para que casi no
    /// frene.
    pub fn show(&mut self, simulation: &mut Simulation) -> Result<()> {
        if self.shown.is_some_and(|(last, cost)| last.elapsed() < PERIOD.max(20 * cost)) {
            return Ok(());
        }
        let start = Instant::now();
        let text = serde_json::to_vec(&Frame::take(&self.experiment, simulation)?)?;
        // Se escribe siempre encima, y el primer renglón dice si lo que se lee está completo.
        let mut bytes = format!("{} {}\n", text.len(), checksum(&text)).into_bytes();
        bytes.extend(text);
        self.file.rewind()?;
        self.file.write_all(&bytes)?;
        self.shown = Some((start, start.elapsed()));
        Ok(())
    }
}

/// Una simulación en marcha en otro programa.
#[derive(Clone, Debug)]
pub struct Live {
    pub name: String,
    pub experiment: Experiment,
    pub(crate) path: PathBuf,
}

/// Las que se pueden mirar en este momento, por nombre.
pub fn list_live(folder: &Path) -> Vec<Live> {
    let mut found: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let name = path.file_stem()?.to_str()?.to_owned();
            let frame =
                path.extension().is_some_and(|e| e == EXTENSION).then(|| Frame::read(&path));
            let frame = frame.flatten().filter(Frame::is_fresh)?;
            Some(Live { name, experiment: frame.experimento, path })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// FNV-1a: alcanza para notar un cuadro a medio escribir.
fn checksum(bytes: &[u8]) -> String {
    let mix = |sum: u64, byte: &u8| (sum ^ *byte as u64).wrapping_mul(0x100_0000_01b3);
    format!("{:016x}", bytes.iter().fold(0xcbf2_9ce4_8422_2325, mix))
}
