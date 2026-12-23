use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sim_air::WindConfig;
use sim_core::{Control, Layer, RigidBackend, Simulation, Variation};
use sim_rigid::{Model, Mujoco};

/// Un experimento, tal como se escribe en `experimentos/*.toml`.
///
/// Los campos llevan el nombre que tienen en el archivo. La referencia completa está en
/// `docs/experimentos.md`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Experiment {
    pub nombre: String,
    #[serde(default)]
    pub descripcion: String,
    /// Archivo MJCF, relativo al del experimento.
    pub modelo: PathBuf,
    /// Pose inicial definida en el modelo. Sin ella se usa la pose por defecto.
    #[serde(default)]
    pub pose: Option<String>,
    #[serde(default = "one")]
    pub mundos: usize,
    #[serde(default)]
    pub semilla: u64,
    /// Duración de un tick en segundos. Sin él se usa la que indica el modelo.
    #[serde(default)]
    pub paso: Option<f64>,
    /// Hilos de cálculo. Con cero se usan todos los permitidos en el equipo.
    #[serde(default)]
    pub hilos: usize,
    #[serde(default)]
    pub variacion: VariationConfig,
    #[serde(default)]
    pub control: ControlConfig,
    #[serde(default)]
    pub capas: Layers,
}

/// Diferencias iniciales entre mundos, en radianes o metros según la articulación.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct VariationConfig {
    pub posicion: f64,
    pub velocidad: f64,
}

/// Quién mueve los actuadores. Ver [`Control`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "lowercase", deny_unknown_fields)]
pub enum ControlConfig {
    #[default]
    Ninguno,
    Senoidal {
        frecuencia: f64,
        amplitud: Vec<f64>,
        #[serde(default)]
        centro: Vec<f64>,
        /// En vueltas: 0,5 es media onda de desfase.
        #[serde(default)]
        fase: Vec<f64>,
    },
    Azar {
        /// Fracción del rango de cada actuador, de 0 a 1.
        amplitud: f64,
        /// Segundos que se mantiene cada valor.
        periodo: f64,
    },
}

/// Capas activas sobre la base. Una capa ausente no se crea.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Layers {
    pub viento: Option<Wind>,
}

/// Capa de viento. Ver [`WindConfig`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Wind {
    pub velocidad: [f32; 3],
    pub densidad: f32,
    pub arrastre: f32,
}

impl Default for Wind {
    fn default() -> Self {
        let WindConfig { velocity, density, drag } = WindConfig::default();
        Self { velocidad: velocity, densidad: density, arrastre: drag }
    }
}

fn one() -> usize {
    1
}

impl Experiment {
    /// Lee y valida un archivo. La ruta del modelo queda resuelta respecto de él.
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("no se pudo leer {}", path.display()))?;
        let mut experiment: Self =
            toml::from_str(&text).with_context(|| format!("en {}", path.display()))?;
        experiment.modelo = path.parent().unwrap_or(Path::new("")).join(&experiment.modelo);
        experiment.validate().with_context(|| format!("en {}", path.display()))?;
        Ok(experiment)
    }

    fn validate(&self) -> Result<()> {
        ensure!(!self.nombre.trim().is_empty(), "falta el nombre");
        ensure!(self.mundos > 0, "mundos debe ser al menos 1");
        if let Some(dt) = self.paso {
            ensure!(dt.is_finite() && dt > 0.0, "paso debe ser mayor que cero");
        }
        ensure!(
            self.variacion.posicion.is_finite() && self.variacion.velocidad.is_finite(),
            "variacion debe tener valores finitos"
        );
        if let ControlConfig::Azar { periodo, amplitud } = &self.control {
            ensure!(
                periodo.is_finite() && *periodo > 0.0,
                "control.periodo debe ser mayor que cero"
            );
            ensure!((0.0..=1.0).contains(amplitud), "control.amplitud debe estar entre 0 y 1");
        }
        if let Some(w) = &self.capas.viento {
            ensure!(w.velocidad.iter().all(|v| v.is_finite()), "viento.velocidad no es válida");
            ensure!(
                w.densidad >= 0.0 && w.arrastre >= 0.0,
                "viento: densidad y arrastre no pueden ser negativos"
            );
        }
        Ok(())
    }

    /// Si los estados de uno se pueden cargar en el otro sin cambiar su significado.
    ///
    /// Los hilos no influyen en el resultado, y la descripción es solo texto.
    pub fn is_compatible(&self, other: &Self) -> bool {
        let plain = |e: &Self| Self { hilos: 0, descripcion: String::new(), ..e.clone() };
        plain(self) == plain(other)
    }

    /// Compila el modelo y crea la simulación en el instante cero.
    pub fn build(&self) -> Result<Simulation> {
        self.validate()?;
        let mut model = Model::from_file(&self.modelo)?;
        if let Some(dt) = self.paso {
            model.set_timestep(dt)?;
        }
        self.assemble(model)
    }

    /// Une el modelo con las capas. Es el único lugar que conoce el backend concreto.
    pub(crate) fn assemble(&self, model: Model) -> Result<Simulation> {
        let rigid = Mujoco::new(model, self.mundos, self.hilos, self.pose.as_deref())?;
        let mut layers: Vec<Box<dyn Layer>> = Vec::new();
        if let Some(w) = self.capas.viento {
            let config =
                WindConfig { velocity: w.velocidad, density: w.densidad, drag: w.arrastre };
            layers.push(Box::new(sim_air::Wind::new(config, rigid.info())));
        }
        let control = match self.control.clone() {
            ControlConfig::Ninguno => Control::None,
            ControlConfig::Senoidal { frecuencia, amplitud, centro, fase } => Control::Sine {
                frequency: frecuencia,
                amplitude: amplitud,
                center: centro,
                phase: fase,
            },
            ControlConfig::Azar { amplitud, periodo } => {
                Control::Random { amplitude: amplitud, period: periodo }
            }
        };
        let variation =
            Variation { position: self.variacion.posicion, velocity: self.variacion.velocidad };
        Simulation::new(Box::new(rigid), layers, control, variation, self.semilla)
    }
}

/// Lee todos los experimentos de una carpeta, ordenados por nombre de archivo.
///
/// Un archivo con errores no oculta a los demás: se devuelve su mensaje.
pub fn list_experiments(folder: &Path) -> Result<Vec<Result<Experiment>>> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(folder)
        .with_context(|| format!("no se pudo abrir la carpeta {}", folder.display()))?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|e| e == "toml"))
        .collect();
    paths.sort();
    Ok(paths.iter().map(|path| Experiment::load(path)).collect())
}
