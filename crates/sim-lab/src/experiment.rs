use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Deserializer, Serialize};
use sim_core::{
    JointKind, ParamKind, Params, Quantity, Repeat, RigidBackend, RigidInfo, Simulation, Spec,
    Value, Variation,
};
use sim_rigid::{Added, Model, Mujoco};

use crate::{Catalog, Module, PieceKind, modules};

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
    /// Archivo MJCF, relativo al del experimento, o un cuerpo de un módulo:
    /// `autor/modulo:pieza`.
    pub modelo: PathBuf,
    /// Otros modelos en la misma escena.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agrega: Vec<AddedConfig>,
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
    /// Módulos que necesita, y la versión mínima de cada uno.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub requiere: BTreeMap<String, String>,
}

/// Un modelo que se une al principal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddedConfig {
    /// Como el modelo principal: un archivo o un cuerpo de un módulo.
    pub modelo: PathBuf,
    /// Va delante de sus nombres, como en `caja/tapa`. Sin él, sale del modelo.
    #[serde(default)]
    pub nombre: Option<String>,
    /// Dónde queda su origen, en metros.
    #[serde(default)]
    pub posicion: [f64; 3],
    /// Sin él, depende de si el módulo dice que es un escenario.
    #[serde(default)]
    pub entorno: Option<Surroundings>,
}

/// Qué pasa con lo que un modelo agregado tiene fijo al mundo, sin ser un cuerpo: suelo,
/// paredes, luces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Surroundings {
    /// No se trae.
    #[serde(rename = "no")]
    Ignore,
    /// Se suma a lo que ya haya.
    #[serde(rename = "suma")]
    Add,
    /// Ocupa el lugar de lo que tenga el principal.
    #[serde(rename = "reemplaza")]
    Replace,
}

impl AddedConfig {
    fn complete(&mut self) -> Result<()> {
        ensure!(self.posicion.iter().all(|x| x.is_finite()), "posicion debe tener valores finitos");
        if self.nombre.is_none() {
            let name = match self.modelo.to_str().and_then(modules::reference) {
                Some((id, piece)) => piece.or(id.split('/').next_back()).map(str::to_owned),
                None => self.modelo.file_stem().map(|stem| stem.to_string_lossy().into_owned()),
            };
            self.nombre = name;
        }
        check_name(self.name())
    }

    fn name(&self) -> &str {
        self.nombre.as_deref().unwrap_or_default()
    }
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
        check_name(name)?;
        self.usa.take_if(|usa| usa == name);
        spec.complete(&mut self.valores)
    }
}

fn check_name(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty() && name.chars().all(|c| matches!(c, 'a'..='z' | '0'..='9' | '-' | '_')),
        "el nombre solo admite minúsculas sin tildes, números y guiones"
    );
    Ok(())
}

/// Las primeras versiones guardaban `null` en las capas inactivas.
fn active<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, LayerConfig>, D::Error> {
    let layers = BTreeMap::<String, Option<LayerConfig>>::deserialize(deserializer)?;
    let mut active: BTreeMap<_, _> =
        layers.into_iter().filter_map(|(name, layer)| Some((name, layer?))).collect();
    // El panel compara el encabezado guardado antes de abrir la simulación.
    // Una opción nueva con su valor por defecto conserva la compatibilidad.
    if !active.is_empty() {
        let catalog = Catalog::builtin();
        for (name, layer) in &mut active {
            if let Ok(kind) = catalog.layer(layer.kind(name)) {
                kind.spec()
                    .complete(&mut layer.valores)
                    .map_err(|e| serde::de::Error::custom(format!("en capas.{name}: {e:#}")))?;
            }
        }
    }
    Ok(active)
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
        experiment.locate(path, catalog).with_context(|| format!("en {}", path.display()))?;
        Ok(experiment)
    }

    /// Comprueba los valores y resuelve las rutas y las piezas de módulos.
    fn locate(&mut self, path: &Path, catalog: &Catalog) -> Result<()> {
        let library = catalog.library();
        for (id, least) in &self.requiere {
            library.require(id, least)?;
        }
        self.complete(catalog)?;
        // Uno que vino en un módulo solo puede usar lo suyo y lo de otros módulos.
        let owner = library.owner(path);
        let folder = match owner {
            Some(_) => modules::real(path)?.parent().expect("es un archivo").to_owned(),
            None => path.parent().unwrap_or(Path::new("")).to_owned(),
        };
        let place = Place { folder: &folder, owner, catalog };
        self.modelo = place.model(&self.modelo).context("en modelo")?.0;
        for added in &mut self.agrega {
            let found = place.model(&added.modelo);
            let (file, scenery) = found.with_context(|| format!("en agrega, {}", added.name()))?;
            added.modelo = file;
            let usual = if scenery { Surroundings::Replace } else { Surroundings::Ignore };
            added.entorno.get_or_insert(usual);
        }
        let ControlConfig { tipo, valores } = &mut self.control;
        place.resolve(catalog.control(tipo)?.spec(), valores).context("en control")?;
        if owner.is_some() && tipo == sim_brain::BRAIN {
            let address = valores.text("direccion");
            ensure!(
                sim_brain::is_local(address),
                "en control: un módulo no puede elegir conectarse a otro equipo, como {address}"
            );
        }
        for (name, layer) in &mut self.capas {
            place
                .resolve(catalog.layer(layer.kind(name))?.spec(), &mut layer.valores)
                .with_context(|| format!("en capas.{name}"))?;
        }
        for (name, meter) in &mut self.medidas {
            place
                .resolve(catalog.meter(meter.kind(name))?.spec(), &mut meter.valores)
                .with_context(|| format!("en medidas.{name}"))?;
        }
        Ok(())
    }

    /// Comprueba los valores y agrega los que falten, para que dos experimentos que
    /// significan lo mismo sean iguales.
    pub fn complete(&mut self, catalog: &Catalog) -> Result<()> {
        ensure!(!self.nombre.trim().is_empty(), "falta el nombre");
        ensure!(self.mundos > 0, "mundos debe ser al menos 1");
        let mut names = BTreeSet::new();
        for added in &mut self.agrega {
            let of = |added: &AddedConfig| format!("en agrega, {}", added.modelo.display());
            added.complete().with_context(|| of(added))?;
            ensure!(
                names.insert(added.name().to_owned()),
                "{}: ya hay otro que se llama {}. Indique un nombre distinto",
                of(added),
                added.name()
            );
        }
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
        let mut model = complete.compile()?;
        if let Some(dt) = self.paso {
            model.set_timestep(dt)?;
        }
        complete.assemble(model, catalog)
    }

    fn compile(&self) -> Result<Model> {
        if self.agrega.is_empty() {
            return Model::from_file(&self.modelo);
        }
        let surroundings = |added: &AddedConfig| added.entorno.unwrap_or(Surroundings::Ignore);
        let pieces: Vec<_> = self
            .agrega
            .iter()
            .map(|added| Added {
                path: &added.modelo,
                name: added.name(),
                position: added.posicion,
                surroundings: surroundings(added) != Surroundings::Ignore,
            })
            .collect();
        let replaced = self.agrega.iter().any(|a| surroundings(a) == Surroundings::Replace);
        Model::from_scene(&self.modelo, !replaced, &pieces)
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

/// Desde dónde se leen los archivos que nombra un experimento.
struct Place<'a> {
    folder: &'a Path,
    /// El módulo que lo trajo.
    owner: Option<&'a Module>,
    catalog: &'a Catalog,
}

impl Place<'_> {
    /// El archivo de un modelo, y si es el escenario de un módulo.
    fn model(&self, path: &Path) -> Result<(PathBuf, bool)> {
        if let Some((id, piece)) = path.to_str().and_then(modules::reference) {
            let piece = self.catalog.library().find(id)?.piece(PieceKind::Model, piece)?;
            return Ok((piece.file.clone(), piece.scenery));
        }
        let file = self.file(path)?;
        if let Some(module) = self.owner {
            module.check_model(&file)?;
        }
        Ok((file, false))
    }

    fn file(&self, path: &Path) -> Result<PathBuf> {
        let path = self.folder.join(path);
        self.owner.map_or(Ok(path.clone()), |module| module.inside(&path))
    }

    /// Completa las rutas de los parámetros que son archivos.
    fn resolve(&self, spec: &Spec, values: &mut Params) -> Result<()> {
        for param in spec.params.iter().filter(|param| param.kind == ParamKind::File) {
            let Some(Value::Text(path)) = values.get_mut(&param.id) else { continue };
            let file = match modules::reference(path) {
                Some((id, piece)) => {
                    let module = self.catalog.library().find(id)?;
                    module.piece(PieceKind::Nerves, piece)?.file.clone()
                }
                None => self.file(Path::new(path)).with_context(|| param.id.clone())?,
            };
            *path = file.to_string_lossy().into_owned();
        }
        Ok(())
    }
}

/// Prueba un módulo entero sin instalarlo: compila cada cuerpo y prepara cada experimento.
/// Devuelve lo que falla.
pub fn check_module(module: &Module, catalog: &Catalog) -> Vec<String> {
    let mut catalog = catalog.clone();
    catalog.set_library(catalog.library().clone().with(module.clone()));
    let mut problems = Vec::new();
    for piece in &module.pieces {
        let result = match piece.kind {
            PieceKind::Model => Model::from_file(&piece.file).map(|_| ()),
            PieceKind::Experiment => Experiment::load(&piece.file, &catalog)
                .and_then(|experiment| experiment.build(&catalog))
                .map(|_| ()),
            // Dependen del cuerpo: los prueba el experimento que los use.
            PieceKind::Nerves => Ok(()),
        };
        if let Err(e) = result {
            problems.push(format!("{}: {e:#}", piece.name));
        }
    }
    problems
}

/// Los experimentos que traen los módulos, junto con el módulo de cada uno.
pub fn list_module_experiments(catalog: &Catalog) -> Vec<(&Module, Result<Experiment>)> {
    let modules = catalog.library().modules().iter();
    modules
        .flat_map(|module| module.pieces(PieceKind::Experiment).map(move |piece| (module, piece)))
        .map(|(module, piece)| (module, Experiment::load(&piece.file, catalog)))
        .collect()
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
