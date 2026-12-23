use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sim_core::{Params, Simulation, Snapshot, SnapshotHeader};
use sim_rigid::Model;

use crate::{Catalog, ControlConfig, Experiment};

const EXTENSION: &str = "simestado";

/// Lo que el laboratorio agrega a cada estado.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Meta {
    nombre: String,
    experimento: Experiment,
    mujoco: String,
    /// Segundos desde 1970.
    creado: u64,
}

impl Meta {
    fn read(text: &str) -> Result<Self> {
        let mut meta: Self = serde_json::from_str(text).context("encabezado inválido")?;
        // Uno anterior a un parámetro no lo trae, y significa su valor por defecto. Lo que no
        // sea de este catálogo se completa al abrirlo.
        let mut complete = meta.experimento.clone();
        if complete.complete(&Catalog::builtin()).is_ok() {
            meta.experimento = complete;
        }
        Ok(meta)
    }
}

/// Un estado disponible para cargar.
#[derive(Clone, Debug)]
pub struct SavedState {
    pub path: PathBuf,
    pub name: String,
    pub experiment: Experiment,
    pub tick: u64,
    /// Segundos simulados.
    pub time: f64,
    /// Segundos desde 1970.
    pub created: u64,
}

/// Lo que se acaba de guardar.
#[derive(Clone, Debug)]
pub struct Saved {
    pub path: PathBuf,
    /// Qué pasó con lo que vive fuera del simulador, como un cerebro.
    pub note: Option<String>,
}

/// Carpeta de estados, con una subcarpeta por experimento.
#[derive(Clone, Debug)]
pub struct StateStore {
    root: PathBuf,
}

impl StateStore {
    /// La carpeta se crea al guardar el primer estado.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Guarda la simulación. Si el nombre ya existe agrega un número, nunca reemplaza.
    pub fn save(
        &self,
        name: &str,
        experiment: &Experiment,
        simulation: &mut Simulation,
    ) -> Result<Saved> {
        let name = name.trim();
        ensure!(!name.is_empty(), "el estado necesita un nombre");
        let owner = slug(&experiment.nombre);
        let folder = self.root.join(&owner);
        std::fs::create_dir_all(&folder)
            .with_context(|| format!("no se pudo crear {}", folder.display()))?;
        let base = slug(name);
        let (path, name) = (1..)
            .map(|n| match n {
                1 => (folder.join(format!("{base}.{EXTENSION}")), name.to_owned()),
                n => (folder.join(format!("{base}-{n}.{EXTENSION}")), format!("{name} ({n})")),
            })
            .find(|(path, _)| !path.exists())
            .expect("la secuencia es infinita");
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let note = simulation.checkpoint(&format!("{owner}-{stem}"));
        write_state(&path, &name, experiment, simulation)?;
        Ok(Saved { path, note })
    }

    /// Borra el archivo. No se puede deshacer.
    pub fn remove(&self, state: &SavedState) -> Result<()> {
        std::fs::remove_file(&state.path)
            .with_context(|| format!("no se pudo borrar {}", state.path.display()))
    }

    /// Estados de todos los experimentos, del más reciente al más antiguo.
    ///
    /// Los archivos ilegibles se devuelven aparte, para poder avisar.
    pub fn list(&self) -> (Vec<SavedState>, Vec<String>) {
        let (mut states, mut problems) = (Vec::new(), Vec::new());
        let folders = std::fs::read_dir(&self.root).into_iter().flatten().flatten();
        for file in folders.filter_map(|f| std::fs::read_dir(f.path()).ok()).flatten().flatten() {
            let path = file.path();
            if path.extension().is_none_or(|e| e != EXTENSION) {
                continue;
            }
            match describe(&path) {
                Ok(state) => states.push(state),
                Err(e) => problems.push(format!("{}: {e:#}", path.display())),
            }
        }
        states.sort_by(|a, b| (b.created, b.tick, &b.path).cmp(&(a.created, a.tick, &a.path)));
        (states, problems)
    }
}

fn write_state(
    path: &Path,
    name: &str,
    experiment: &Experiment,
    simulation: &Simulation,
) -> Result<()> {
    let meta = Meta {
        nombre: name.to_owned(),
        experimento: experiment.clone(),
        mujoco: sim_rigid::mujoco_version(),
        creado: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()),
    };
    simulation.save(serde_json::to_string(&meta)?).write(path)
}

fn describe(path: &Path) -> Result<SavedState> {
    let header = SnapshotHeader::read(path)?;
    let meta = Meta::read(&header.meta)?;
    Ok(SavedState {
        path: path.to_owned(),
        name: meta.nombre,
        experiment: meta.experimento,
        tick: header.tick,
        time: header.tick as f64 * header.dt,
        created: meta.creado,
    })
}

/// Abre un estado como una simulación nueva.
///
/// Usa el modelo incluido en el archivo, así que funciona aunque el original haya
/// cambiado o ya no exista.
pub fn open_state(path: &Path, catalog: &Catalog) -> Result<(Experiment, Simulation)> {
    let (snapshot, mut experiment, model) = read(path)?;
    experiment.complete(catalog)?;
    let mut simulation = experiment.assemble(model, catalog)?;
    simulation.restore(&snapshot)?;
    Ok((experiment, simulation))
}

/// Repite desde el principio una sesión que movió un cerebro, sin él.
pub fn open_recording(path: &Path, catalog: &Catalog) -> Result<(Experiment, Simulation)> {
    let (_, mut experiment, model) = read(path)?;
    ensure!(experiment.is_recorded(), "{} no tiene órdenes grabadas", path.display());
    let mut valores = Params::default();
    valores.set("archivo", &*path.to_string_lossy());
    experiment.control = ControlConfig { tipo: sim_brain::RECORDING.into(), valores };
    experiment.complete(catalog)?;
    let simulation = experiment.assemble(model, catalog)?;
    Ok((experiment, simulation))
}

fn read(path: &Path) -> Result<(Snapshot, Experiment, Model)> {
    let snapshot = Snapshot::read(path)?;
    let meta = Meta::read(&snapshot.meta)?;
    let current = sim_rigid::mujoco_version();
    ensure!(
        meta.mujoco == current,
        "el estado se guardó con MuJoCo {} y este simulador usa {current}",
        meta.mujoco
    );
    let model = Model::from_blob(snapshot.section("modelo")?)?;
    Ok((snapshot, meta.experimento, model))
}

/// Lleva una simulación en marcha a un estado guardado del mismo experimento.
pub(crate) fn return_to(
    path: &Path,
    experiment: &Experiment,
    simulation: &mut Simulation,
) -> Result<()> {
    let snapshot = Snapshot::read(path)?;
    let meta = Meta::read(&snapshot.meta)?;
    ensure!(
        meta.experimento.is_compatible(experiment),
        "el estado se guardó con otra configuración: ábralo como experimento nuevo"
    );
    simulation.restore(&snapshot)
}

/// Convierte un nombre en uno seguro para un archivo.
fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().to_lowercase().chars() {
        match c {
            c if c.is_alphanumeric() => out.push(c),
            _ if !out.ends_with('-') => out.push('-'),
            _ => {}
        }
    }
    let out: String = out.trim_matches('-').chars().take(60).collect();
    if out.is_empty() { "sin-nombre".to_owned() } else { out }
}

#[cfg(test)]
mod tests {
    use super::slug;

    #[test]
    fn slugs_never_leave_the_folder() {
        assert_eq!(slug("Antes del salto!"), "antes-del-salto");
        assert_eq!(slug("../../etc/passwd"), "etc-passwd");
        assert_eq!(slug(" .. "), "sin-nombre");
        assert_eq!(slug("Cuadrúpedo 2"), "cuadrúpedo-2");
    }
}
