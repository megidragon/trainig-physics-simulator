//! Módulos de otras personas: se importan, se usan, y no salen de su carpeta.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use sim_lab::{Catalog, Experiment, Library, Module, check_module, list_module_experiments};
use tempfile::{TempDir, tempdir};
use zip::write::SimpleFileOptions;

const MANIFEST: &str = r#"
formato = 1
[modulo]
id = "ana/cosas"
nombre = "Cosas"
version = "1.2.0"
licencia = "MIT"
[[modelo]]
id = "bola"
nombre = "Bola"
clase = "objeto"
archivo = "modelos/bola.xml"
[[experimento]]
id = "caer"
nombre = "Caer"
archivo = "experimentos/caer.toml"
"#;
const MODEL: &str = r#"<mujoco><worldbody><body name="bola" pos="0 0 1"><freejoint/>
<geom size="0.1"/></body></worldbody></mujoco>"#;
const EXPERIMENT: &str = "nombre = \"Caer\"\nmodelo = \"../modelos/bola.xml\"\n";

fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ejemplos/modulo")
}

fn files() -> Vec<(&'static str, &'static str)> {
    vec![
        ("modulo.toml", MANIFEST),
        ("modelos/bola.xml", MODEL),
        ("experimentos/caer.toml", EXPERIMENT),
    ]
}

/// Escribe un módulo, con esos archivos en lugar de los de siempre.
fn write(folder: &Path, changes: &[(&str, &str)]) {
    let mut all: Vec<(&str, &str)> = files();
    all.extend(changes);
    for (name, text) in all {
        let path = folder.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

fn module(changes: &[(&str, &str)]) -> TempDir {
    let folder = tempdir().unwrap();
    write(folder.path(), changes);
    folder
}

fn pack(path: &Path, files: &[(&str, &str)]) {
    let mut out = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for (name, text) in files {
        out.start_file(*name, SimpleFileOptions::default()).unwrap();
        out.write_all(text.as_bytes()).unwrap();
    }
    out.finish().unwrap();
}

fn library(root: &Path) -> Library {
    let (library, problems) = Library::open(root);
    assert!(problems.is_empty(), "{problems:?}");
    library
}

fn catalog(root: &Path) -> Catalog {
    let mut catalog = Catalog::builtin();
    catalog.set_library(library(root));
    catalog
}

fn text(source: impl AsRef<Path>) -> String {
    source.as_ref().to_str().unwrap().to_owned()
}

/// Cuántas cosas hay en una carpeta, también las ocultas.
fn count(path: &Path) -> usize {
    fs::read_dir(path).map_or(0, |entries| entries.count())
}

#[test]
fn the_human_body_works() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cuerpo-humano");
    let module = Module::load(&folder).unwrap();
    assert_eq!(check_module(&module, &Catalog::builtin()), Vec::<String>::new());
}

#[test]
fn the_example_is_installed_used_and_removed() {
    let root = tempdir().unwrap();
    let candidate = library(root.path()).fetch(&text(example())).unwrap();
    assert!(library(root.path()).modules().is_empty(), "revisar no instala");
    candidate.install().unwrap();

    let catalog = catalog(root.path());
    let found = list_module_experiments(&catalog);
    let [(_, Ok(experiment))] = &found[..] else { panic!("{found:?}") };
    let mut simulation = experiment.build(&catalog).unwrap();
    let up = simulation.info().channel("cuerpo/tentetieso/posicion").unwrap();
    assert_eq!(up.len, 3);
    let mut view = sim_core::WorldView::default();
    simulation.view(0, &mut view);
    let lying = view.com[2];
    simulation.advance(10_000).unwrap();
    simulation.view(0, &mut view);
    // De pie, el peso queda más abajo que volcado.
    assert!(view.com[2] < lying - 0.05, "{lying} a {}", view.com[2]);
    let head = view.positions.last().unwrap()[2];
    assert!(head > 0.6, "la cabeza está a {head}");

    let library = catalog.library();
    assert!(library.experiment("ejemplo/tentetieso").unwrap().unwrap().is_file());
    library.remove("ejemplo/tentetieso").unwrap();
    assert_eq!(count(root.path()), 0, "quedaron restos");
}

/// Como los que genera GitHub, con todo dentro de una carpeta, y también sin ella.
#[test]
fn a_zip_replaces_the_previous_version() {
    let (root, zips) = (tempdir().unwrap(), tempdir().unwrap());
    let path = zips.path().join("cosas.zip");
    pack(&path, &files());
    let candidate = library(root.path()).fetch(&text(&path)).unwrap();
    assert_eq!(candidate.replaces, None);
    candidate.install().unwrap();

    let newer = MANIFEST.replace("1.2.0", "1.3.0");
    pack(
        &path,
        &[
            ("cosas-main/modulo.toml", newer.as_str()),
            ("cosas-main/modelos/bola.xml", MODEL),
            ("cosas-main/experimentos/caer.toml", EXPERIMENT),
        ],
    );
    let candidate = library(root.path()).fetch(&text(&path)).unwrap();
    assert_eq!(candidate.replaces.unwrap().to_string(), "1.2.0");
    // Descartar deja la que había.
    drop(candidate);
    assert_eq!(library(root.path()).modules()[0].version.to_string(), "1.2.0");
    library(root.path()).fetch(&text(&path)).unwrap().install().unwrap();
    assert_eq!(library(root.path()).modules()[0].version.to_string(), "1.3.0");
    assert_eq!(count(root.path()), 1);
    assert_eq!(check_module(&library(root.path()).modules()[0], &Catalog::builtin()), [""; 0]);
}

#[test]
fn a_dangerous_zip_writes_nothing() {
    let outside = tempdir().unwrap();
    let root = outside.path().join("modulos");
    let path = outside.path().join("malo.zip");
    let before = |extra: usize| assert_eq!(count(outside.path()), extra);
    let refuse = |expected: &str| {
        let error = format!("{:#}", library(&root).fetch(&text(&path)).unwrap_err());
        assert!(error.contains(expected), "{error}");
        assert_eq!(count(&root), 0, "quedaron restos");
    };
    for name in ["../fuera.txt", "../../fuera.txt", "/tmp/fuera-simulador.txt", "a\\..\\b.txt"] {
        let mut all = files();
        all.push((name, "x"));
        pack(&path, &all);
        refuse("sale de la carpeta");
    }
    assert!(!Path::new("/tmp/fuera-simulador.txt").exists());

    let mut out = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    out.add_symlink("modelos", "/etc", SimpleFileOptions::default()).unwrap();
    out.finish().unwrap();
    refuse("es un enlace");

    fs::write(&path, "esto no es un zip").unwrap();
    refuse("no es un .zip válido");
    // Comprimido ocupa muy poco, y abierto no termina nunca.
    let mut out = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    let zeros = vec![0u8; 1 << 20];
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    out.start_file("grande.bin", options).unwrap();
    for _ in 0..513 {
        out.write_all(&zeros).unwrap();
    }
    out.finish().unwrap();
    assert!(path.metadata().unwrap().len() < 2 << 20);
    refuse("ocupa más de 512 MB");
    before(2);
}

#[test]
fn modules_stay_in_their_folder() {
    let link = "<mujoco><asset><mesh file='../../secreto.stl'/></asset></mujoco>";
    let include = "<mujoco><include file='partes/otro.xml'/></mujoco>";
    let nervous = r#"nombre = "x"
modelo = "../modelos/bola.xml"
[control]
tipo = "cerebro"
nervios = "../n.toml"
direccion = "DIR"
"#;
    let away = nervous.replace("DIR", "example.com:80");
    let near = nervous.replace("DIR", "127.0.0.1:8765");
    let file = MANIFEST.replace("modelos/bola.xml", "../bola.xml");
    // Lo que falla al leer el módulo.
    for (changes, expected) in [
        (vec![("modelos/bola.xml", link)], "sale de la carpeta del módulo"),
        (
            vec![("modelos/bola.xml", include), ("modelos/partes/otro.xml", link)],
            "en modelos/partes/otro.xml: <mesh file=\"../../secreto.stl\">",
        ),
        (vec![("modulo.toml", file.as_str())], "../bola.xml sale de la carpeta del módulo"),
    ] {
        let folder = module(&changes);
        let error = format!("{:#}", Module::load(folder.path()).unwrap_err());
        assert!(error.contains(expected), "{error}");
    }
    // Lo que falla al leer su experimento.
    let bad_model = ("experimentos/otra.xml", link);
    for (experiment, expected) in [
        ("nombre = \"x\"\nmodelo = \"../../x.xml\"", "../../x.xml sale de la carpeta"),
        ("nombre = \"x\"\nmodelo = \"/etc/passwd\"", "/etc/passwd está fuera de la carpeta"),
        ("nombre = \"x\"\nmodelo = \"otra.xml\"", "sale de la carpeta del módulo"),
        (away.as_str(), "no puede elegir conectarse a otro equipo, como example.com:80"),
        (near.as_str(), ""),
    ] {
        let folder =
            module(&[("experimentos/caer.toml", experiment), bad_model, ("n.toml", "formato = 1")]);
        let root = tempdir().unwrap();
        library(root.path()).fetch(&text(folder.path())).unwrap().install().unwrap();
        let catalog = catalog(root.path());
        let (_, result) = list_module_experiments(&catalog).remove(0);
        match expected {
            "" => assert!(result.is_ok(), "{result:?}"),
            _ => {
                let error = format!("{:#}", result.unwrap_err());
                assert!(error.contains(expected), "{error}");
            }
        }
    }
    // En Windows, crear un enlace necesita permisos de administrador.
    #[cfg(unix)]
    {
        let folder = module(&[]);
        std::os::unix::fs::symlink("/etc", folder.path().join("modelos/mallas")).unwrap();
        let error = format!("{:#}", Module::load(folder.path()).unwrap_err());
        assert!(error.contains("modelos/mallas es un enlace"), "{error}");
    }
}

#[test]
fn problems_are_explained() {
    for (old, new, expected) in [
        ("ana/cosas", "Ana/Cosas", "tiene que ser autor/nombre"),
        ("ana/cosas", "../..", "tiene que ser autor/nombre"),
        ("1.2.0", "nueva", "«nueva» no es una versión"),
        ("formato = 1", "formato = 2", "el formato 2 no se admite"),
        ("\"MIT\"", "\"\"", "falta licencia"),
        ("\"objeto\"", "\"cosa\"", "unknown variant `cosa`"),
        ("nombre = \"Caer\"", "nombre = \"Caer\"\npeso = 3", "unknown field `peso`"),
        ("[[experimento]]", "[[capa]]", "trae código ([[capa]])"),
        ("modelos/bola.xml", "modelos/cubo.xml", "no existe modelos/cubo.xml"),
    ] {
        let folder = module(&[("modulo.toml", &MANIFEST.replace(old, new))]);
        let error = format!("{:#}", Module::load(folder.path()).unwrap_err());
        assert!(error.contains(expected), "{new}: {error}");
    }
    let empty = tempdir().unwrap();
    let error = format!("{:#}", library(empty.path()).fetch(&text(empty.path())).unwrap_err());
    assert!(error.contains("no contiene un modulo.toml"), "{error}");
    let error = check_module(
        &Module::load(module(&[("modelos/bola.xml", "<mujoco><nada/></mujoco>")]).path()).unwrap(),
        &Catalog::builtin(),
    );
    assert_eq!(error.len(), 2, "{error:?}");
}

/// Uno roto no impide usar los demás, y un experimento propio puede usar sus piezas.
#[test]
fn experiments_use_pieces_of_modules() {
    let root = tempdir().unwrap();
    write(&root.path().join("ana/cosas"), &[]);
    write(&root.path().join("luis/roto"), &[("modulo.toml", "formato = 1")]);
    write(&root.path().join("luis/movido"), &[]);
    let (library, problems) = Library::open(root.path());
    assert_eq!((library.modules().len(), problems.len()), (1, 2), "{problems:?}");
    let mut catalog = Catalog::builtin();
    catalog.set_library(library);

    let file = tempfile::NamedTempFile::new().unwrap();
    let load = |body: &str| {
        fs::write(&file, format!("nombre = \"x\"\n{body}")).unwrap();
        Experiment::load(file.path(), &catalog)
    };
    for body in [
        "modelo = \"ana/cosas:bola\"",
        "modelo = \"ana/cosas\"\n[requiere]\n\"ana/cosas\" = \"1.1\"",
    ] {
        load(body).unwrap().build(&catalog).unwrap().advance(10).unwrap();
    }
    for (body, expected) in [
        ("modelo = \"eva/peces:pez\"", "falta el módulo eva/peces"),
        ("modelo = \"ana/cosas:gato\"", "no tiene modelo «gato». Disponibles: ana/cosas:bola"),
        (
            "modelo = \"a.xml\"\n[requiere]\n\"ana/cosas\" = \"1.3\"",
            "necesita ana/cosas 1.3.0, y está instalada la 1.2.0",
        ),
        ("modelo = \"a.xml\"\n[requiere]\n\"eva/peces\" = \"1\"", "necesita la versión 1.0.0"),
    ] {
        let error = format!("{:#}", load(body).unwrap_err());
        assert!(error.contains(expected), "{error}");
    }
}
