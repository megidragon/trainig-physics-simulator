//! El módulo usado desde Python, comparado con el simulador sin él.
//!
//! Necesita Python 3.12 o posterior con NumPy. Se puede indicar cuál en `PYTHON`.
#![cfg(unix)]

use std::{
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
};

use sim_core::{Channel, ControlContext, Controller, Kind, Snapshot, Spec};
use sim_lab::{Catalog, Experiment, Library, StateStore, list_experiments};

const WORLDS: usize = 5;
const STEPS: usize = 50;
const TICKS: u32 = 3;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// El módulo recién compilado. Según la versión de Cargo queda junto a estas pruebas, o en una
/// carpeta hermana de la suya: `build/sim-py/<código>/out`. Ahí puede haber varios, y el que
/// se acaba de compilar es el más nuevo.
fn library() -> PathBuf {
    let tests = std::env::current_exe().unwrap();
    let beside = tests.with_file_name("libsim_py.so");
    if beside.exists() {
        return beside;
    }
    let builds = tests.ancestors().nth(3).unwrap().read_dir().unwrap();
    let built = builds.map(|build| build.unwrap().path().join("out/libsim_py.so"));
    let newest = built.filter(|file| file.exists()).max_by_key(|file| {
        let modified = file.metadata().and_then(|data| data.modified());
        modified.unwrap()
    });
    newest.expect("Cargo no dejó el módulo donde se esperaba")
}

/// Python con el módulo recién compilado a mano, o nada si en este equipo no se puede probar.
fn python(folder: &Path) -> Option<Command> {
    let python = std::env::var("PYTHON").unwrap_or_else(|_| "python3".into());
    let check = "import sys, numpy; sys.exit(sys.version_info < (3, 12))";
    let usable = Command::new(&python).args(["-c", check]).output();
    if !usable.is_ok_and(|output| output.status.success()) {
        // Con `eprintln!` no se vería: se esconde lo que escriben las pruebas que pasan.
        let warning = "AVISO: sin Python 3.12 con NumPy no se prueba el módulo de Python\n";
        std::io::stderr().write_all(warning.as_bytes()).unwrap();
        return None;
    }
    std::os::unix::fs::symlink(library(), folder.join("sim_py.so")).unwrap();
    let mut command = Command::new(python);
    command.current_dir(root()).env("PYTHONPATH", folder).env("PYTHONDONTWRITEBYTECODE", "1");
    Some(command)
}

#[test]
fn works_from_python() {
    let folder = tempfile::tempdir().unwrap();
    let Some(mut python) = python(folder.path()) else { return };
    let output = python.arg("crates/sim-py/tests/puente.py").output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

/// El entrenador y la red que viene con el proyecto. Sin PyTorch prueba solo la red.
#[test]
fn trains_a_network() {
    let folder = tempfile::tempdir().unwrap();
    let Some(mut python) = python(folder.path()) else { return };
    let output = python.arg("entrenamiento/pruebas.py").output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

#[test]
fn opens_the_experiments_of_a_module() {
    let folder = tempfile::tempdir().unwrap();
    let Some(mut python) = python(folder.path()) else { return };
    let (library, _) = Library::open(folder.path().join("modulos"));
    let module = root().join("ejemplos/modulo");
    library.fetch(module.to_str().unwrap()).unwrap().install().unwrap();
    let code = "import sim_py; name = 'ejemplo/tentetieso:enderezarse'; \
                sim_py.Simulator(name).step(); \
                sim_py.Environment(name, ['articulacion/0/velocidad'], limit=5).reset()";
    let output = python.current_dir(folder.path()).args(["-c", code]).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

/// Da las órdenes que dio Python y anota lo que siente en cada una.
struct Replay {
    commands: Vec<f32>,
    reads: Vec<Channel>,
    sensed: Arc<Mutex<Vec<f32>>>,
}

impl Controller for Replay {
    fn reads(&self) -> &[Channel] {
        &self.reads
    }

    fn interval(&self) -> Option<u64> {
        Some(TICKS.into())
    }

    fn decide(&mut self, ctx: &ControlContext, commands: &mut [f32]) -> anyhow::Result<()> {
        self.sensed.lock().unwrap().extend(ctx.inputs);
        let step = ctx.tick as usize / TICKS as usize;
        commands.copy_from_slice(&self.commands[step * commands.len()..][..commands.len()]);
        Ok(())
    }
}

/// Con cada experimento y órdenes distintas en cada mundo, termina en el mismo estado que
/// sin Python, y en el camino siente lo mismo. Todo bit a bit.
#[test]
fn same_result_as_without_python() {
    let folder = tempfile::tempdir().unwrap();
    let Some(mut python) = python(folder.path()) else { return };
    let output = python
        .arg("crates/sim-py/tests/repetir.py")
        .arg(folder.path())
        .args([WORLDS, STEPS, TICKS as usize].map(|n| n.to_string()))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));

    let numbers = |path: PathBuf| -> Vec<f32> {
        let bytes = std::fs::read(path).unwrap();
        bytes.as_chunks().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
    };
    let (states, problems) = StateStore::new(folder.path()).list();
    assert!(problems.is_empty(), "{problems:?}");
    let experiments = list_experiments(&root().join("experimentos"), &Catalog::builtin()).unwrap();
    assert_eq!(states.len(), experiments.len());
    for experiment in experiments {
        let mut experiment: Experiment = experiment.unwrap();
        let name = experiment.nombre.clone();
        let saved = states.iter().find(|s| s.experiment.nombre == name).unwrap();
        let file = |what: &str| {
            let stem = saved.path.file_stem().unwrap().to_str().unwrap();
            numbers(folder.path().join(format!("{stem}.{what}")))
        };
        let (commands, sensed) = (file("ordenes"), Arc::<Mutex<Vec<f32>>>::default());
        let spec = Spec { id: "repetir".into(), name: "".into(), help: "".into(), params: vec![] };
        let log = sensed.clone();
        let kind = Kind::<dyn Controller>::new(spec, move |_, info| {
            Ok(Box::new(Replay {
                commands: commands.clone(),
                reads: info.channels().into_iter().map(|c| c.channel).collect(),
                sensed: log.clone(),
            }))
        });
        let mut catalog = Catalog::builtin();
        catalog.add_control(kind.unwrap()).unwrap();
        experiment.mundos = WORLDS;
        experiment.semilla = 7;
        // Si Python los hiciera, el estado tendría una sección más.
        experiment.intentos = None;
        experiment.control = Default::default();
        experiment.control.tipo = "repetir".into();
        let mut simulation = experiment.build(&catalog).unwrap();
        simulation.advance(STEPS as u32 * TICKS).unwrap();

        let (state, expected) = (Snapshot::read(&saved.path).unwrap(), simulation.save("".into()));
        assert_eq!(state.tick, expected.tick);
        assert!(state.sections == expected.sections, "{name} termina distinto");
        let bits = |values: &[f32]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        assert!(bits(&file("sentidos")) == bits(&sensed.lock().unwrap()), "{name} siente distinto");
    }
}
