use std::{
    collections::HashSet,
    fmt,
    path::{Component, Path, PathBuf},
    str::FromStr,
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::Deserialize;

/// El único archivo obligatorio de un módulo.
pub(crate) const MANIFEST: &str = "modulo.toml";
const FORMAT: u32 = 1;
/// Un módulo más grande que esto casi seguro no es un módulo.
pub(crate) const MAX_FILES: usize = 10_000;
pub(crate) const MAX_BYTES: u64 = 512 << 20;
const MAX_TEXT: u64 = 64 << 20;

/// `mayor.menor.parche`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl FromStr for Version {
    type Err = anyhow::Error;

    /// Lo que falte vale cero.
    fn from_str(text: &str) -> Result<Self> {
        let number = |part: &str| {
            let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            digits.then(|| part.parse().ok()).flatten()
        };
        let parts: Option<Vec<u32>> = text.split('.').map(number).collect();
        match parts.as_deref() {
            Some([a]) => Ok(Self(*a, 0, 0)),
            Some([a, b]) => Ok(Self(*a, *b, 0)),
            Some([a, b, c]) => Ok(Self(*a, *b, *c)),
            _ => bail!("«{text}» no es una versión, como 1.0.0"),
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

impl Version {
    /// Si sirve para quien pide `least`: igual o más nueva, sin cambios que rompan.
    pub fn serves(self, least: Self) -> bool {
        // Antes de la 1.0, cada versión menor puede romper algo.
        let same = self.0 == least.0 && (self.0 > 0 || self.1 == least.1);
        same && self >= least
    }
}

/// Qué clase de contenido es una pieza.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieceKind {
    Model,
    Experiment,
    Nerves,
}

impl PieceKind {
    fn section(self) -> &'static str {
        match self {
            Self::Model => "modelo",
            Self::Experiment => "experimento",
            Self::Nerves => "nervios",
        }
    }
}

/// Un cuerpo, un experimento o un archivo de nervios de un módulo.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub kind: PieceKind,
    pub id: String,
    pub name: String,
    pub file: PathBuf,
    /// Si es un modelo de clase escenario: importa lo que tiene fijo al mundo.
    pub scenery: bool,
}

/// Un módulo leído y comprobado. Sus archivos no salen de su carpeta.
#[derive(Clone, Debug, PartialEq)]
pub struct Module {
    /// `autor/nombre`.
    pub id: String,
    pub name: String,
    pub version: Version,
    pub license: String,
    pub description: String,
    pub authors: Vec<String>,
    pub page: String,
    pub pieces: Vec<Piece>,
    pub folder: PathBuf,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    formato: u32,
    modulo: About,
    #[serde(default)]
    modelo: Vec<ModelEntry>,
    #[serde(default)]
    experimento: Vec<Entry>,
    #[serde(default)]
    nervios: Vec<NervesEntry>,
    // Llevan código, que todavía no se admite.
    #[serde(default)]
    capa: Vec<toml::Table>,
    #[serde(default)]
    control: Vec<toml::Table>,
    #[serde(default)]
    medidor: Vec<toml::Table>,
    #[serde(default)]
    herramienta: Vec<toml::Table>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct About {
    id: String,
    nombre: String,
    version: String,
    licencia: String,
    #[serde(default)]
    descripcion: String,
    #[serde(default)]
    autores: Vec<String>,
    #[serde(default)]
    pagina: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    nombre: String,
    archivo: String,
    #[serde(default, rename = "descripcion")]
    _descripcion: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelEntry {
    id: String,
    nombre: String,
    archivo: String,
    clase: Class,
    #[serde(default, rename = "descripcion")]
    _descripcion: String,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Class {
    Criatura,
    Objeto,
    Escenario,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NervesEntry {
    id: String,
    nombre: String,
    archivo: String,
    /// Para qué cuerpo sirven.
    modelo: String,
    #[serde(default, rename = "descripcion")]
    _descripcion: String,
}

impl Module {
    /// Lee la carpeta de un módulo y comprueba todo lo que se puede sin ejecutarlo.
    pub fn load(folder: &Path) -> Result<Self> {
        let folder =
            real(folder).with_context(|| format!("no se pudo abrir {}", folder.display()))?;
        check_files(&folder)?;
        let path = folder.join(MANIFEST);
        ensure!(path.is_file(), "no contiene un {MANIFEST}, así que no es un módulo");
        let manifest: Manifest =
            toml::from_str(&read_text(&path)?).with_context(|| format!("en {MANIFEST}"))?;
        Self::check(manifest, folder).with_context(|| format!("en {MANIFEST}"))
    }

    fn check(manifest: Manifest, folder: PathBuf) -> Result<Self> {
        let Manifest { formato, modulo: about, modelo, experimento, nervios, .. } = &manifest;
        ensure!(*formato == FORMAT, "el formato {formato} no se admite: se esperaba {FORMAT}");
        let parts: Vec<_> = about.id.split('/').collect();
        ensure!(
            parts.len() == 2 && parts.iter().all(|part| is_name(part)),
            "id «{}»: tiene que ser autor/nombre, en minúsculas sin tildes, números y guiones",
            about.id
        );
        for (key, value) in [("nombre", &about.nombre), ("licencia", &about.licencia)] {
            ensure!(!value.trim().is_empty(), "falta {key}");
        }
        for (section, pieces) in [
            ("capa", &manifest.capa),
            ("control", &manifest.control),
            ("medidor", &manifest.medidor),
            ("herramienta", &manifest.herramienta),
        ] {
            ensure!(
                pieces.is_empty(),
                "trae código ([[{section}]]), y esta versión del simulador solo admite cuerpos, \
                 experimentos y nervios"
            );
        }

        let mut module = Self {
            id: about.id.clone(),
            name: about.nombre.clone(),
            version: about.version.parse()?,
            license: about.licencia.clone(),
            description: about.descripcion.clone(),
            authors: about.autores.clone(),
            page: about.pagina.clone(),
            pieces: Vec::new(),
            folder,
        };
        let entries = modelo
            .iter()
            .map(|e| (PieceKind::Model, &e.id, &e.nombre, &e.archivo))
            .chain(
                experimento.iter().map(|e| (PieceKind::Experiment, &e.id, &e.nombre, &e.archivo)),
            )
            .chain(nervios.iter().map(|e| (PieceKind::Nerves, &e.id, &e.nombre, &e.archivo)));
        for (kind, id, name, file) in entries {
            let of = || format!("en [[{}]] «{id}»", kind.section());
            ensure!(is_name(id), "{}: el id lleva minúsculas sin tildes, números y guiones", of());
            let repeated = module.pieces.iter().any(|piece| piece.kind == kind && piece.id == *id);
            ensure!(!repeated, "{}: está repetido", of());
            let file = module.inside(&module.folder.join(file)).with_context(of)?;
            if kind == PieceKind::Model {
                module.check_model(&file).with_context(of)?;
            }
            let scenery = kind == PieceKind::Model
                && modelo.iter().any(|e| e.id == *id && e.clase == Class::Escenario);
            let (id, name) = (id.clone(), name.clone());
            module.pieces.push(Piece { kind, id, name, file, scenery });
        }
        ensure!(!module.pieces.is_empty(), "no aporta ninguna pieza");
        for NervesEntry { id, modelo, .. } in nervios {
            let known =
                modelo.contains('/') || module.piece(PieceKind::Model, Some(modelo)).is_ok();
            ensure!(known, "en [[nervios]] «{id}»: el módulo no tiene el modelo «{modelo}»");
        }
        Ok(module)
    }

    /// La ruta real de un archivo, que tiene que estar dentro del módulo.
    pub(crate) fn inside(&self, path: &Path) -> Result<PathBuf> {
        let shown = shown(path, &self.folder);
        // Primero sin mirar el disco, para no revelar qué existe fuera.
        let mut depth = 0i32;
        let relative = path.strip_prefix(&self.folder).ok();
        for part in relative.into_iter().flat_map(Path::components) {
            depth += match part {
                Component::Normal(_) => 1,
                Component::CurDir => 0,
                Component::ParentDir => -1,
                _ => i32::MIN / 2,
            };
            ensure!(depth >= 0, "{shown} sale de la carpeta del módulo");
        }
        ensure!(relative.is_some(), "{shown} está fuera de la carpeta del módulo");
        let real = real(path).map_err(|_| anyhow!("no existe {shown}"))?;
        ensure!(real.starts_with(&self.folder), "{shown} sale de la carpeta del módulo");
        ensure!(real.is_file(), "{shown} no es un archivo");
        Ok(real)
    }

    /// Un modelo nombra otros archivos, y quien los abre es MuJoCo, que no pone límites.
    pub(crate) fn check_model(&self, path: &Path) -> Result<()> {
        let mut pending = vec![self.inside(path)?];
        let mut seen = HashSet::new();
        while let Some(path) = pending.pop() {
            if !seen.insert(path.clone()) {
                continue;
            }
            let shown = shown(&path, &self.folder);
            let included = check_xml(&read_text(&path)?).with_context(|| format!("en {shown}"))?;
            if included.is_empty() {
                continue;
            }
            // La carpeta de la que parte MuJoCo depende de cómo se incluya: se revisan todos
            // los que se llamen así.
            let names: HashSet<_> =
                included.iter().filter_map(|file| Path::new(file).file_name()).collect();
            walk(&self.folder, &mut |file, _| {
                if file.file_name().is_some_and(|name| names.contains(name)) {
                    pending.push(file.to_owned());
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    /// La pieza con ese identificador. Sin él, la única que haya de ese tipo.
    pub fn piece(&self, kind: PieceKind, id: Option<&str>) -> Result<&Piece> {
        let all: Vec<_> = self.pieces.iter().filter(|piece| piece.kind == kind).collect();
        let found = match (id, &all[..]) {
            (None, [only]) => Some(*only),
            (None, _) => None,
            (Some(id), all) => all.iter().find(|piece| piece.id == id).copied(),
        };
        found.with_context(|| {
            let ids: Vec<_> = all.iter().map(|p| format!("{}:{}", self.id, p.id)).collect();
            let what = match id {
                Some(id) => format!("{} no tiene {} «{id}»", self.id, kind.section()),
                None => format!("hay que indicar qué {} de {}", kind.section(), self.id),
            };
            format!(
                "{what}. Disponibles: {}",
                match ids.is_empty() {
                    true => "ninguno".to_owned(),
                    false => ids.join(", "),
                }
            )
        })
    }

    /// Lo que conviene saber antes de importarlo, en unas líneas.
    pub fn summary(&self) -> Vec<String> {
        let mut head = format!("{} {}, licencia {}", self.id, self.version, self.license);
        if !self.authors.is_empty() {
            head += &format!(", de {}", self.authors.join(", "));
        }
        let mut lines = vec![head];
        lines
            .extend([&self.description, &self.page].into_iter().filter(|s| !s.is_empty()).cloned());
        for (kind, name) in [
            (PieceKind::Model, "Cuerpos"),
            (PieceKind::Experiment, "Experimentos"),
            (PieceKind::Nerves, "Nervios"),
        ] {
            let names: Vec<_> = self.pieces(kind).map(|piece| piece.name.as_str()).collect();
            if !names.is_empty() {
                lines.push(format!("{name}: {}", names.join(", ")));
            }
        }
        lines.push("No contiene código.".into());
        lines
    }

    /// Las piezas de un tipo, en el orden del archivo.
    pub fn pieces(&self, kind: PieceKind) -> impl Iterator<Item = &Piece> {
        self.pieces.iter().filter(move |piece| piece.kind == kind)
    }
}

/// La ruta completa y sin enlaces. Windows le antepone `\\?\`, que esconde los `..` al unir
/// rutas y que MuJoCo no entiende.
pub(crate) fn real(path: &Path) -> std::io::Result<PathBuf> {
    let path = path.canonicalize()?;
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        // Una carpeta de red no se puede escribir sin él.
        Some(plain) if !plain.starts_with("UNC") => Ok(plain.into()),
        _ => Ok(path),
    }
}

/// Una ruta como se escribe en `modulo.toml`: desde la carpeta, y con `/` en cualquier sistema.
pub(crate) fn shown(path: &Path, folder: &Path) -> String {
    let path = path.strip_prefix(folder).unwrap_or(path);
    path.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/")
}

/// Minúsculas sin tildes, números y guiones, sin empezar por un guion.
fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && !text.starts_with('-')
        && text.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

/// Separa `autor/modulo:pieza`. No es una referencia si parece la ruta de un archivo.
pub(crate) fn reference(text: &str) -> Option<(&str, Option<&str>)> {
    let (module, piece) = match text.split_once(':') {
        Some((module, piece)) => (module, Some(piece)),
        None => (text, None),
    };
    let (author, name) = module.split_once('/')?;
    let valid = is_name(author) && is_name(name) && piece.is_none_or(is_name);
    valid.then_some((module, piece))
}

fn read_text(path: &Path) -> Result<String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let size = path.metadata().with_context(|| format!("no se pudo leer {name}"))?.len();
    ensure!(size <= MAX_TEXT, "{name} es demasiado grande");
    std::fs::read_to_string(path).with_context(|| format!("no se pudo leer {name}"))
}

/// Rechaza las rutas que salen de la carpeta. Devuelve los archivos que incluye.
fn check_xml(text: &str) -> Result<Vec<String>> {
    let document = roxmltree::Document::parse(text).context("no es un XML válido")?;
    let mut included = Vec::new();
    for node in document.descendants().filter(roxmltree::Node::is_element) {
        let tag = node.tag_name().name();
        for attribute in node.attributes() {
            let (name, value) = (attribute.name(), attribute.value().trim());
            let local = value.strip_prefix("package://").unwrap_or(value);
            let parts = || local.split(['/', '\\']);
            // Solo un archivo o una carpeta puede empezar con una barra: hay nombres así.
            let is_path = name.contains("file") || name.contains("dir");
            let absolute = local.starts_with(['/', '\\', '~']) || local.contains(':');
            ensure!(
                !parts().any(|part| part.trim() == "..") && !(is_path && absolute),
                "<{tag} {name}=\"{value}\"> sale de la carpeta del módulo"
            );
            if name == "file" && matches!(tag, "include" | "model") {
                let lower = value.to_lowercase();
                ensure!(
                    lower.ends_with(".xml") || lower.ends_with(".urdf"),
                    "<{tag} {name}=\"{value}\"> tiene que ser un .xml o un .urdf"
                );
                included.push(value.to_owned());
            }
        }
    }
    Ok(included)
}

/// Recorre los archivos, salvo la historia de Git. Los enlaces no se siguen: son un error.
pub(crate) fn walk(folder: &Path, visit: &mut dyn FnMut(&Path, u64) -> Result<()>) -> Result<()> {
    let mut folders = vec![folder.to_owned()];
    let (mut count, mut bytes) = (0, 0);
    while let Some(current) = folders.pop() {
        for entry in std::fs::read_dir(&current)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            if current == folder && entry.file_name() == ".git" {
                continue;
            }
            count += 1;
            ensure!(count <= MAX_FILES, "tiene más de {MAX_FILES} archivos");
            if kind.is_dir() {
                folders.push(path);
                continue;
            }
            let shown = shown(&path, folder);
            ensure!(kind.is_file(), "{shown} es un enlace o un archivo especial, y no se admiten");
            let size = entry.metadata()?.len();
            bytes += size;
            ensure!(bytes <= MAX_BYTES, "ocupa más de {} MB", MAX_BYTES >> 20);
            visit(&path, size)?;
        }
    }
    Ok(())
}

fn check_files(folder: &Path) -> Result<()> {
    walk(folder, &mut |_, _| Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_know_what_they_serve() {
        let serves =
            |have: &str, need: &str| have.parse::<Version>().unwrap().serves(need.parse().unwrap());
        assert!(serves("1.2.3", "1.0") && serves("1.2.3", "1") && serves("0.3.1", "0.3"));
        assert!(!serves("1.2.3", "1.3") && !serves("2.0.0", "1.0") && !serves("0.4.0", "0.3"));
        for text in ["", "1.", "a", "1.2.3.4", "+1", "1.0-beta"] {
            assert!(text.parse::<Version>().is_err(), "{text}");
        }
    }

    #[test]
    fn a_path_is_not_a_reference() {
        assert_eq!(reference("ana/animales"), Some(("ana/animales", None)));
        assert_eq!(reference("ana/animales:gato"), Some(("ana/animales", Some("gato"))));
        for text in ["../modelos/a.xml", "a.xml", "a", "/ana/animales", "Ana/x", "a/b/c", "a/b:"] {
            assert_eq!(reference(text), None, "{text}");
        }
    }

    #[test]
    fn a_model_cannot_name_files_outside() {
        let check = |inner: &str| check_xml(&format!("<mujoco>{inner}</mujoco>"));
        for bad in [
            "<asset><mesh file='/etc/passwd'/></asset>",
            "<asset><mesh file='../x.stl'/></asset>",
            "<asset><mesh file='a/..\\..\\x.stl'/></asset>",
            "<asset><mesh file='&#46;./x.stl'/></asset>",
            "<asset><texture fileup='&#x2f;etc/passwd'/></asset>",
            "<asset><mesh file='file:///etc/passwd'/></asset>",
            "<compiler meshdir='/etc'/>",
            "<compiler assetdir='..'/>",
            "<mesh filename='package://../../x.stl'/>",
            "<include file='otro.txt'/>",
        ] {
            assert!(check(bad).is_err(), "{bad}");
        }
        assert!(check_xml("<!DOCTYPE x [<!ENTITY a '/etc'>]><mujoco/>").is_err());
        let good = "<compiler meshdir='mallas'/><body name='/torso' pos='.5 .1 0' dir='0 0 -1'/>\
                    <include file='./partes/brazo.xml'/><mesh filename='package://a/b.stl'/>";
        assert_eq!(check(good).unwrap(), ["./partes/brazo.xml"]);
    }
}
