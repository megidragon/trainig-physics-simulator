use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Deserializer, Serialize};
use sim_core::{ParamKind, Params, RigidBackend, Simulation, Spec, Value, Variation};
use sim_rigid::{Model, Mujoco};

use crate::Catalog;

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
    /// Capas activas sobre la base, por nombre. Una capa ausente no se crea.
    #[serde(default, deserialize_with = "active")]
    pub capas: BTreeMap<String, LayerConfig>,
    /// Medidores activos, por nombre. Lo que miden son los canales `medida/<nombre>/…`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub medidas: BTreeMap<String, LayerConfig>,
}

/// Diferencias iniciales entre mundos, en radianes o metros según la articulación.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct VariationConfig {
    pub posicion: f64,
    pub velocidad: f64,
}

/// Quién mueve los motores: un control del [`Catalog`] y sus valores.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ControlConfig {
    pub tipo: String,
    #[serde(flatten)]
    pub valores: Params,
}

impl Default for ControlConfig {
    fn default() -> Self {
        Self { tipo: "ninguno".into(), valores: Params::default() }
    }
}

/// Una capa o un medidor activos, y sus valores.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LayerConfig {
    /// Pieza del [`Catalog`]. Sin él, es la que se llama igual que la sección. Permite
    /// usar la misma varias veces, con otros nombres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usa: Option<String>,
    #[serde(flatten)]
    pub valores: Params,
}

impl LayerConfig {
    /// Identificador en el catálogo. `name` es el de la sección.
    pub fn kind<'a>(&'a self, name: &'a str) -> &'a str {
        self.usa.as_deref().unwrap_or(name)
    }

    fn complete(&mut self, name: &str, spec: &Spec) -> Result<()> {
        ensure!(
            !name.is_empty()
                && name.chars().all(|c| matches!(c, 'a'..='z' | '0'..='9' | '-' | '_')),
            "el nombre solo admite minúsculas sin tildes, números y guiones"
        );
        self.usa.take_if(|usa| usa == name);
        spec.complete(&mut self.valores)
    }
}

/// Las primeras versiones guardaban `null` en las capas inactivas.
fn active<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, LayerConfig>, D::Error> {
    let layers = BTreeMap::<String, Option<LayerConfig>>::deserialize(deserializer)?;
    Ok(layers.into_iter().filter_map(|(name, layer)| Some((name, layer?))).collect())
}

fn one() -> usize {
    1
}

impl Experiment {
    /// Lee y valida un archivo. Las rutas que contiene quedan resueltas respecto de él.
    pub fn load(path: &Path, catalog: &Catalog) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("no se pudo leer {}", path.display()))?;
        let mut experiment: Self =
            toml::from_str(&text).with_context(|| format!("en {}", path.display()))?;
        experiment.complete(catalog).with_context(|| format!("en {}", path.display()))?;
        let folder = path.parent().unwrap_or(Path::new(""));
        experiment.modelo = folder.join(&experiment.modelo);
        let ControlConfig { tipo, valores } = &mut experiment.control;
        resolve(catalog.control(tipo)?.spec(), valores, folder);
        for (name, layer) in &mut experiment.capas {
            resolve(catalog.layer(layer.kind(name))?.spec(), &mut layer.valores, folder);
        }
        for (name, meter) in &mut experiment.medidas {
            resolve(catalog.meter(meter.kind(name))?.spec(), &mut meter.valores, folder);
        }
        Ok(experiment)
    }

    /// Comprueba los valores y agrega los que falten, para que dos experimentos que
    /// significan lo mismo sean iguales.
    pub fn complete(&mut self, catalog: &Catalog) -> Result<()> {
        ensure!(!self.nombre.trim().is_empty(), "falta el nombre");
        ensure!(self.mundos > 0, "mundos debe ser al menos 1");
        if let Some(dt) = self.paso {
            ensure!(dt.is_finite() && dt > 0.0, "paso debe ser mayor que cero");
        }
        ensure!(
            self.variacion.posicion.is_finite() && self.variacion.velocidad.is_finite(),
            "variacion debe tener valores finitos"
        );
        let ControlConfig { tipo, valores } = &mut self.control;
        catalog.control(tipo)?.spec().complete(valores).context("en control")?;
        for (name, layer) in &mut self.capas {
            let spec = catalog.layer(layer.kind(name))?.spec();
            layer.complete(name, spec).with_context(|| format!("en capas.{name}"))?;
        }
        for (name, meter) in &mut self.medidas {
            let spec = catalog.meter(meter.kind(name))?.spec();
            meter.complete(name, spec).with_context(|| format!("en medidas.{name}"))?;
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

    /// Si lo mueve un cerebro, que no puede volver atrás en el tiempo.
    pub fn has_brain(&self) -> bool {
        self.control.tipo == sim_brain::BRAIN
    }

    /// Si sus estados se pueden repetir con [`open_recording`](crate::open_recording).
    pub fn is_recorded(&self) -> bool {
        sim_brain::is_recorded(&self.control.tipo, &self.control.valores)
    }

    /// Compila el modelo y crea la simulación en el instante cero.
    pub fn build(&self, catalog: &Catalog) -> Result<Simulation> {
        let mut complete = self.clone();
        complete.complete(catalog)?;
        let mut model = Model::from_file(&self.modelo)?;
        if let Some(dt) = self.paso {
            model.set_timestep(dt)?;
        }
        complete.assemble(model, catalog)
    }

    /// Une el modelo con las capas y el control, que ya tienen que estar completos. Es el
    /// único lugar que conoce el backend concreto.
    pub(crate) fn assemble(&self, model: Model, catalog: &Catalog) -> Result<Simulation> {
        let rigid = Mujoco::new(model, self.mundos, self.hilos, self.pose.as_deref())?;
        let info = rigid.info();
        let layers = self
            .capas
            .iter()
            .map(|(name, layer)| {
                let built = catalog.layer(layer.kind(name))?.build(&layer.valores, info);
                Ok((name.clone(), built.with_context(|| format!("en capas.{name}"))?))
            })
            .collect::<Result<Vec<_>>>()?;
        let meters = self
            .medidas
            .iter()
            .map(|(name, meter)| {
                let built = catalog.meter(meter.kind(name))?.build(&meter.valores, info);
                Ok((name.clone(), built.with_context(|| format!("en medidas.{name}"))?))
            })
            .collect::<Result<_>>()?;
        let ControlConfig { tipo, valores } = &self.control;
        let control = catalog
            .control(tipo)?
            .build(valores, &info.with_meters(&meters))
            .context("en control")?;
        let variation =
            Variation { position: self.variacion.posicion, velocity: self.variacion.velocidad };
        Simulation::new(Box::new(rigid), layers, meters, control, variation, self.semilla)
    }
}

/// Completa las rutas de los parámetros que son archivos.
fn resolve(spec: &Spec, values: &mut Params, folder: &Path) {
    for param in spec.params.iter().filter(|param| param.kind == ParamKind::File) {
        if let Some(Value::Text(path)) = values.get_mut(&param.id) {
            *path = folder.join(&*path).to_string_lossy().into_owned();
        }
    }
}

/// Lee todos los experimentos de una carpeta, ordenados por nombre de archivo.
///
/// Un archivo con errores no oculta a los demás: se devuelve su mensaje.
pub fn list_experiments(folder: &Path, catalog: &Catalog) -> Result<Vec<Result<Experiment>>> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(folder)
        .with_context(|| format!("no se pudo abrir la carpeta {}", folder.display()))?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|e| e == "toml"))
        .collect();
    paths.sort();
    Ok(paths.iter().map(|path| Experiment::load(path, catalog)).collect())
}
