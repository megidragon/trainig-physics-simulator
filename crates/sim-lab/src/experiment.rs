use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Deserializer, Serialize};
use sim_core::{
    JointKind, ParamKind, Params, Quantity, Repeat, RigidBackend, RigidInfo, Simulation, Spec,
    Value, Variation,
};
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
    /// Con ellos, cada mundo vuelve a empezar al lograr la tarea o al agotarse el tiempo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intentos: Option<AttemptsConfig>,
}

/// Diferencias al empezar, entre mundos y entre intentos. En radianes o metros según la
/// articulación.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct VariationConfig {
    pub posicion: f64,
    pub velocidad: f64,
    /// Cuánto se corre cada cuerpo suelto, por su nombre: metros en `x`, `y` y `z`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub objetos: BTreeMap<String, [f64; 3]>,
}

impl VariationConfig {
    fn resolve(&self, info: &RigidInfo) -> Result<Variation> {
        let object = |(name, reach): (&String, &[f64; 3])| {
            let loose = |joint: &sim_core::Joint| {
                joint.kind == JointKind::Free && info.bodies[joint.body].name == *name
            };
            let joint = info.joints.iter().position(loose);
            let joint = joint.with_context(|| {
                let free = info.joints.iter().filter(|joint| joint.kind == JointKind::Free);
                let names: Vec<_> = free.map(|j| info.bodies[j.body].name.as_str()).collect();
                format!(
                    "{name} no es un cuerpo suelto. Los hay: {}",
                    match names.is_empty() {
                        true => "ninguno".to_owned(),
                        false => names.join(", "),
                    }
                )
            })?;
            Ok((joint, *reach))
        };
        let objects = self.objetos.iter().map(object).collect::<Result<_>>();
        let objects = objects.context("en variacion.objetos")?;
        Ok(Variation { position: self.posicion, velocity: self.velocidad, objects })
    }
}

/// Cuándo termina cada intento de una tarea.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttemptsConfig {
    /// Medida que dice si se logró: un canal `medida/…`.
    pub logro: String,
    /// Lo que dura un intento sin éxito.
    pub segundos: f64,
    /// Lo que sigue después de lograrlo, para que un cerebro llegue a sentirlo.
    #[serde(default = "a_second")]
    pub tras_lograrlo: f64,
}

fn a_second() -> f64 {
    1.0
}

impl AttemptsConfig {
    fn resolve(&self, info: &RigidInfo) -> Result<Repeat> {
        let channel = info.channel(&self.logro)?;
        ensure!(
            channel.quantity == Quantity::Measure,
            "logro tiene que ser una medida, y {} no lo es",
            self.logro
        );
        let ticks = |seconds: f64| (seconds / info.dt).round() as u64;
        let limit = ticks(self.segundos).max(1);
        Ok(Repeat { goal: channel.index, limit, linger: ticks(self.tras_lograrlo) })
    }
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
        ensure!(
            self.variacion.objetos.values().flatten().all(|reach| reach.is_finite()),
            "variacion.objetos debe tener valores finitos"
        );
        if let Some(AttemptsConfig { segundos, tras_lograrlo, .. }) = self.intentos {
            ensure!(
                segundos.is_finite() && segundos > 0.0,
                "en intentos: segundos debe ser mayor que cero"
            );
            ensure!(
                tras_lograrlo.is_finite() && tras_lograrlo >= 0.0,
                "en intentos: tras_lograrlo no puede ser menor que cero"
            );
        }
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
        let info = info.with_meters(&meters);
        let control = catalog.control(tipo)?.build(valores, &info).context("en control")?;
        let variation = self.variacion.resolve(&info)?;
        let repeat = self.intentos.as_ref().map(|intentos| intentos.resolve(&info));
        let repeat = repeat.transpose().context("en intentos")?;
        let simulation =
            Simulation::new(Box::new(rigid), layers, meters, control, variation, self.semilla)?;
        match repeat {
            Some(repeat) => simulation.repeating(repeat),
            None => Ok(simulation),
        }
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
