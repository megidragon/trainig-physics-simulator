use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, bail, ensure};

use crate::modules::{MANIFEST, MAX_BYTES, MAX_FILES, Module, PieceKind, Version, reference, walk};

/// Dónde se prepara lo que se está importando, dentro de la carpeta de módulos.
const STAGING: &str = ".importando-";
/// Segundos que se espera a una descarga.
const DOWNLOAD: &str = "300";

/// Los módulos instalados: una carpeta `autor/modulo` por cada uno.
#[derive(Clone, Debug, Default)]
pub struct Library {
    root: PathBuf,
    modules: Vec<Module>,
}

impl Library {
    /// Lee la carpeta, que puede no existir. Un módulo con errores no impide usar los
    /// demás: se devuelve su mensaje.
    pub fn open(root: impl Into<PathBuf>) -> (Self, Vec<String>) {
        let mut library = Self { root: root.into(), modules: Vec::new() };
        let mut problems = Vec::new();
        let folders = |path: &Path| -> Vec<PathBuf> {
            let mut found: Vec<_> = std::fs::read_dir(path)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_dir())
                .filter(|path| !path.file_name().unwrap().to_string_lossy().starts_with('.'))
                .collect();
            found.sort();
            found
        };
        for folder in folders(&library.root).iter().flat_map(|author| folders(author)) {
            let shown = folder.strip_prefix(&library.root).unwrap_or(&folder);
            let id = shown.to_string_lossy().into_owned();
            match Module::load(&folder) {
                Ok(module) if module.id == id => library.modules.push(module),
                Ok(module) => problems.push(format!(
                    "módulo {id}: dice llamarse {0}, así que su carpeta tiene que ser {0}",
                    module.id
                )),
                Err(e) => problems.push(format!("módulo {id}: {e:#}")),
            }
        }
        (library, problems)
    }

    /// Por orden alfabético.
    pub fn modules(&self) -> &[Module] {
        &self.modules
    }

    pub fn find(&self, id: &str) -> Result<&Module> {
        self.modules
            .iter()
            .find(|module| module.id == id)
            .with_context(|| format!("falta el módulo {id}. Se importa desde «Módulos…»"))
    }

    /// El archivo de un experimento escrito como `autor/modulo:pieza`. `None` si no lo está.
    pub fn experiment(&self, text: &str) -> Option<Result<PathBuf>> {
        let (id, piece) = reference(text)?;
        let find = || Ok(self.find(id)?.piece(PieceKind::Experiment, piece)?.file.clone());
        Some(find())
    }

    /// Los mismos módulos y uno más, en lugar del que se llame igual.
    pub fn with(mut self, module: Module) -> Self {
        self.modules.retain(|other| other.id != module.id);
        self.modules.push(module);
        self.modules.sort_by(|a, b| a.id.cmp(&b.id));
        self
    }

    /// Comprueba lo que un experimento dice necesitar.
    pub(crate) fn require(&self, id: &str, least: &str) -> Result<()> {
        let least: Version = least.parse().with_context(|| format!("en requiere, {id}"))?;
        let module = self.find(id).with_context(|| format!("necesita la versión {least}"))?;
        ensure!(
            module.version.serves(least),
            "necesita {id} {least}, y está instalada la {}, que no es compatible",
            module.version
        );
        Ok(())
    }

    /// El módulo al que pertenece un archivo.
    pub(crate) fn owner(&self, path: &Path) -> Option<&Module> {
        let path = path.canonicalize().ok()?;
        self.modules.iter().find(|module| path.starts_with(&module.folder))
    }

    /// Trae un módulo sin instalarlo, para poder mirarlo antes. `source` es una carpeta, un
    /// `.zip` o una dirección de GitHub.
    pub fn fetch(&self, source: &str) -> Result<Candidate> {
        let source = source.trim();
        ensure!(!source.is_empty(), "falta indicar de dónde importar");
        std::fs::create_dir_all(&self.root)
            .with_context(|| format!("no se pudo crear {}", self.root.display()))?;
        let staging = Staging::new(&self.root)?;
        let content = staging.0.join("contenido");
        std::fs::create_dir(&content)?;
        let folder = if source.contains("://") {
            let address = Address::parse(source)?;
            let file = staging.0.join("descarga.zip");
            address.download(&file)?;
            unpack(&file, &content)?;
            top(&content)?.join(&address.folder)
        } else {
            let path = Path::new(source);
            if path.is_dir() {
                ensure!(path.join(MANIFEST).is_file(), "{source} no contiene un {MANIFEST}");
                copy(path, &content)?;
                content
            } else {
                ensure!(path.is_file(), "no existe {source}");
                unpack(path, &content)?;
                top(&content)?
            }
        };
        ensure!(
            folder.join(MANIFEST).is_file(),
            "no contiene un {MANIFEST}, así que no es un módulo"
        );
        let module = Module::load(&folder)?;
        let replaces =
            self.modules.iter().find(|old| old.id == module.id).map(|module| module.version);
        Ok(Candidate { module, replaces, root: self.root.clone(), _staging: staging })
    }

    /// Borra un módulo instalado. No se puede deshacer.
    pub fn remove(&self, id: &str) -> Result<()> {
        let folder = &self.find(id)?.folder;
        std::fs::remove_dir_all(folder)
            .with_context(|| format!("no se pudo borrar {}", folder.display()))?;
        // La del autor sobra si no le queda otro.
        let _ = folder.parent().map(std::fs::remove_dir);
        Ok(())
    }
}

/// Un módulo comprobado que todavía no se instaló. Al soltarlo, se descarta.
#[derive(Debug)]
pub struct Candidate {
    pub module: Module,
    /// La versión instalada que reemplazaría.
    pub replaces: Option<Version>,
    root: PathBuf,
    _staging: Staging,
}

impl Candidate {
    /// Lo deja disponible, en lugar de la versión que hubiera.
    pub fn install(self) -> Result<()> {
        let target = self.root.join(&self.module.id);
        let old = self._staging.0.join("anterior");
        std::fs::create_dir_all(target.parent().expect("el identificador tiene dos partes"))?;
        let existed = target.exists();
        if existed {
            std::fs::rename(&target, &old)
                .with_context(|| format!("no se pudo reemplazar {}", target.display()))?;
        }
        std::fs::rename(&self.module.folder, &target)
            .inspect_err(|_| {
                if existed {
                    let _ = std::fs::rename(&old, &target);
                }
            })
            .with_context(|| format!("no se pudo crear {}", target.display()))
    }
}

/// Una carpeta provisoria, que se borra al soltarla.
#[derive(Debug)]
struct Staging(PathBuf);

impl Staging {
    fn new(root: &Path) -> Result<Self> {
        let process = std::process::id();
        for n in 0..1000 {
            let path = root.join(format!("{STAGING}{process}-{n}"));
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e).context("no se pudo preparar la importación"),
            }
        }
        bail!("no se pudo preparar la importación")
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Un repositorio de GitHub, o una carpeta suya.
#[derive(Debug, PartialEq)]
struct Address {
    owner: String,
    name: String,
    /// Rama, etiqueta o commit.
    version: String,
    folder: PathBuf,
}

impl Address {
    fn parse(text: &str) -> Result<Self> {
        let help = "se esperaba una dirección como https://github.com/autor/repositorio";
        let rest = text.strip_prefix("https://github.com/").context(help)?;
        let rest = rest.split(['?', '#']).next().unwrap_or_default();
        let parts: Vec<_> = rest.split('/').filter(|part| !part.is_empty()).collect();
        // Llegan tal cual a la dirección de descarga.
        let safe = |part: &&str| {
            !part.starts_with(['.', '-'])
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        };
        ensure!(parts.iter().all(safe), "la dirección tiene caracteres que no se admiten");
        let (owner, name, version, folder) = match &parts[..] {
            [owner, name] => (owner, name, "HEAD", PathBuf::new()),
            [owner, name, "tree", version, folder @ ..] => {
                (owner, name, *version, folder.iter().collect())
            }
            _ => bail!("{help}"),
        };
        let name = name.strip_suffix(".git").unwrap_or(name);
        Ok(Self { owner: (*owner).into(), name: name.into(), version: version.into(), folder })
    }

    /// Usa el `curl` del sistema, que ya hace falta para instalar MuJoCo.
    fn download(&self, to: &Path) -> Result<()> {
        let Self { owner, name, version, .. } = self;
        let address = format!("https://codeload.github.com/{owner}/{name}/zip/{version}");
        let output = Command::new("curl")
            .args(["--disable", "--fail", "--silent", "--show-error", "--location"])
            .args(["--proto", "=https", "--proto-redir", "=https", "--max-time", DOWNLOAD])
            .args(["--max-filesize", &MAX_BYTES.to_string(), "--output"])
            .arg(to)
            .arg("--")
            .arg(&address)
            .output()
            .context("no se pudo ejecutar curl")?;
        if output.status.success() {
            return Ok(());
        }
        let reason = String::from_utf8_lossy(&output.stderr);
        if reason.contains("404") {
            bail!("no existe {owner}/{name} en GitHub, o es privado");
        }
        bail!("no se pudo descargar: {}", reason.trim())
    }
}

/// La carpeta con el módulo: los `.zip` de GitHub traen todo dentro de una.
fn top(content: &Path) -> Result<PathBuf> {
    if content.join(MANIFEST).is_file() {
        return Ok(content.to_owned());
    }
    let entries: Vec<_> = std::fs::read_dir(content)?.collect::<std::io::Result<_>>()?;
    Ok(match &entries[..] {
        [only] if only.file_type()?.is_dir() => only.path(),
        _ => content.to_owned(),
    })
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    let from = &from.canonicalize()?;
    walk(from, &mut |file, _| {
        let target = to.join(file.strip_prefix(from).expect("está dentro"));
        std::fs::create_dir_all(target.parent().expect("está dentro"))?;
        std::fs::copy(file, &target).with_context(|| format!("al copiar {}", file.display()))?;
        Ok(())
    })
}

fn unpack(file: &Path, to: &Path) -> Result<()> {
    let mut archive = File::open(file)
        .map_err(anyhow::Error::from)
        .and_then(|file| Ok(zip::ZipArchive::new(file)?))
        .context("no es un .zip válido")?;
    ensure!(archive.len() <= MAX_FILES, "tiene más de {MAX_FILES} archivos");
    // El tamaño que declara puede ser falso: se cuenta lo que sale de verdad.
    let mut left = MAX_BYTES;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).context("no es un .zip válido")?;
        let name = entry.name().context("no es un .zip válido")?.into_owned();
        // Una ruta absoluta tampoco se admite, aunque se pudiera abrir como relativa.
        let path = entry.enclosed_name().filter(|_| !name.starts_with('/') && !name.contains('\\'));
        let path = path.with_context(|| format!("{name} sale de la carpeta del módulo"))?;
        ensure!(!entry.is_symlink(), "{name} es un enlace, y no se admiten");
        let target = to.join(&path);
        if entry.is_dir() {
            std::fs::create_dir_all(&target)?;
            continue;
        }
        std::fs::create_dir_all(target.parent().expect("está dentro"))?;
        let mut out = File::create_new(&target).with_context(|| format!("{name} está repetido"))?;
        let copied = std::io::copy(&mut (&mut entry).take(left + 1), &mut out)
            .with_context(|| format!("{name} está dañado"))?;
        ensure!(copied <= left, "ocupa más de {} MB", MAX_BYTES >> 20);
        left -= copied;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_github_addresses() {
        let of = |version: &str, folder: &str| Address {
            owner: "ana".into(),
            name: "animales".into(),
            version: version.into(),
            folder: folder.into(),
        };
        for (text, expected) in [
            ("https://github.com/ana/animales", of("HEAD", "")),
            ("https://github.com/ana/animales.git", of("HEAD", "")),
            ("https://github.com/ana/animales/?tab=readme#uso", of("HEAD", "")),
            ("https://github.com/ana/animales/tree/v1.0/gato/a", of("v1.0", "gato/a")),
        ] {
            assert_eq!(Address::parse(text).unwrap(), expected, "{text}");
        }
        for text in [
            "http://github.com/ana/animales",
            "https://github.com.otro.com/ana/animales",
            "https://github.com/ana",
            "https://github.com/ana/animales/issues/3",
            "https://github.com/ana/animales/tree/main/../../x",
            "https://github.com/ana/ani males",
            "file:///etc",
        ] {
            assert!(Address::parse(text).is_err(), "{text}");
        }
    }
}
