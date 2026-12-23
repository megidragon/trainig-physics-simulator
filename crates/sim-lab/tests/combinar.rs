//! Varios modelos en una escena, con `[[agrega]]`.

use std::{fs, path::Path};

use sim_core::{RigidBackend, Shape, Simulation, Variation, WorldView};
use sim_lab::{Catalog, Experiment, Library, StateStore, check_module, open_state};
use sim_rigid::{Added, Model, Mujoco};
use tempfile::{TempDir, tempdir};

/// Una bola suelta y una rueda con motor, sobre su propio suelo.
const CREATURE: &str = r#"<mujoco model="igual"><option timestep="0.002"/>
<default><geom density="500" friction="0.05"/></default>
<worldbody><light pos="0 0 3"/><geom name="suelo" type="plane" size="0 0 .1"/>
<body name="cuerpo" pos="0 0 1"><freejoint/><geom name="forma" size="0.1"/>
<body name="rueda" pos="0.2 0 0"><joint name="eje" axis="1 0 0"/><geom size="0.05"/></body></body>
</worldbody>
<actuator><motor name="motor" joint="eje" ctrlrange="-0.01 0.01"/></actuator>
<keyframe><key name="alto" qpos="0 0 2 1 0 0 0 0"/></keyframe></mujoco>"#;
/// Una rampa que baja hacia x, y nada que se mueva.
const SCENERY: &str = r#"<mujoco model="igual"><option timestep="0.01"/>
<worldbody><light pos="0 0 9"/>
<geom name="suelo" type="box" friction="0.05" size="4 4 0.5" euler="0 20 0"/></worldbody></mujoco>"#;

fn module(root: &Path, id: &str, class: &str, model: &str) {
    let folder = root.join(id);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("m.xml"), model).unwrap();
    let manifest = format!(
        "formato = 1\n[modulo]\nid = \"{id}\"\nnombre = \"x\"\nversion = \"1.0.0\"\n\
         licencia = \"MIT\"\n[[modelo]]\nid = \"pieza\"\nnombre = \"x\"\nclase = \"{class}\"\n\
         archivo = \"m.xml\"\n"
    );
    fs::write(folder.join("modulo.toml"), manifest).unwrap();
}

/// Una criatura y un escenario en dos módulos, y la criatura también como archivo suelto.
fn setup() -> (TempDir, Catalog) {
    let root = tempdir().unwrap();
    let modules = root.path().join("modulos");
    module(&modules, "ana/animales", "criatura", CREATURE);
    module(&modules, "luis/terrenos", "escenario", SCENERY);
    fs::write(root.path().join("caja.xml"), CREATURE).unwrap();
    let (library, problems) = Library::open(&modules);
    assert!(problems.is_empty(), "{problems:?}");
    let mut catalog = Catalog::builtin();
    catalog.set_library(library);
    (root, catalog)
}

fn load(root: &TempDir, catalog: &Catalog, body: &str) -> anyhow::Result<Experiment> {
    let path = root.path().join("prueba.toml");
    fs::write(&path, format!("nombre = \"x\"\n{body}")).unwrap();
    Experiment::load(&path, catalog)
}

fn problem(root: &TempDir, catalog: &Catalog, body: &str) -> String {
    let built = load(root, catalog, body).and_then(|experiment| experiment.build(catalog));
    format!("{:#}", built.err().expect("tenía que fallar"))
}

fn view(simulation: &mut Simulation, world: usize) -> WorldView {
    let mut view = WorldView::default();
    simulation.view(world, &mut view);
    view
}

fn bodies(simulation: &Simulation) -> Vec<&str> {
    simulation.info().bodies.iter().map(|body| body.name.as_str()).collect()
}

/// Cuántas formas hay fijas al mundo, y cuántas de ellas son planos.
fn fixed(simulation: &Simulation) -> (usize, usize) {
    let geoms = simulation.info().geoms.iter().filter(|geom| geom.body == 0);
    let planes = geoms.clone().filter(|geom| geom.shape == Shape::Plane);
    (geoms.count(), planes.count())
}

#[test]
fn two_modules_share_a_scene_and_its_state_needs_neither() {
    let (root, catalog) = setup();
    let body = "modelo = \"ana/animales\"\nmundos = 3\nhilos = 1\n\
                variacion = { posicion = 0.1, velocidad = 0.5 }\n\
                control = { tipo = \"azar\", amplitud = 1.0 }\n\
                [[agrega]]\nmodelo = \"luis/terrenos\"\nposicion = [0.0, 0.0, -0.6]\n\
                [[agrega]]\nmodelo = \"caja.xml\"\nposicion = [0.0, 1.0, 0.0]\n";
    let experiment = load(&root, &catalog, body).unwrap();
    let mut simulation = experiment.build(&catalog).unwrap();
    // La principal conserva sus nombres y va primero: es la que se mide.
    assert_eq!(bodies(&simulation)[1..], ["cuerpo", "rueda", "caja/cuerpo", "caja/rueda"]);
    assert_eq!(simulation.info().actuators.len(), 2);
    assert_eq!(simulation.info().dt, 0.002);
    // El escenario ocupa el lugar del suelo, y la caja no trae el suyo.
    assert_eq!(fixed(&simulation), (1, 0));

    simulation.advance(600).unwrap();
    for world in 0..3 {
        let view = view(&mut simulation, world);
        for (name, geom) in [("la criatura", 1), ("la caja", 3)] {
            // Rueda por la rampa: avanzó, y está más abajo que donde empezó la superficie.
            let [x, _, z] = view.positions[geom];
            assert!(x > 0.5 && z < -0.1 && z > -2.0, "{name} en {x}, {z}");
        }
    }

    let store = StateStore::new(root.path().join("estados"));
    let saved = store.save("juntos", &experiment, &mut simulation).unwrap();
    for gone in ["modulos", "caja.xml", "prueba.toml"] {
        let path = root.path().join(gone);
        if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) }.unwrap();
    }
    let (reopened, mut other) = open_state(&saved.path, &Catalog::builtin()).unwrap();
    assert_eq!(reopened, experiment);
    simulation.advance(500).unwrap();
    other.advance(500).unwrap();
    for world in 0..3 {
        let (a, b) = (view(&mut simulation, world), view(&mut other, world));
        assert_eq!(a.positions, b.positions);
    }
}

#[test]
fn threads_do_not_change_a_scene() {
    let (root, catalog) = setup();
    let run = |threads: usize| {
        let body = format!(
            "modelo = \"ana/animales\"\nmundos = 7\nhilos = {threads}\n\
             variacion = {{ posicion = 0.1, velocidad = 0.5 }}\ncontrol = {{ tipo = \"azar\" }}\n\
             [[agrega]]\nmodelo = \"luis/terrenos\"\nposicion = [0.0, 0.0, -0.6]\n\
             [[agrega]]\nmodelo = \"caja.xml\"\nposicion = [0.1, 0.0, 0.4]\n"
        );
        let mut simulation = load(&root, &catalog, &body).unwrap().build(&catalog).unwrap();
        simulation.advance(700).unwrap();
        (0..7).map(|world| view(&mut simulation, world).positions).collect::<Vec<_>>()
    };
    assert_eq!(run(1), run(4));
}

#[test]
fn surroundings_can_be_chosen() {
    let (root, catalog) = setup();
    let count = |model: &str, extra: &str| {
        let body = format!("modelo = \"caja.xml\"\n[[agrega]]\nmodelo = \"{model}\"\n{extra}");
        fixed(&load(&root, &catalog, &body).unwrap().build(&catalog).unwrap())
    };
    assert_eq!(count("ana/animales", ""), (1, 1));
    assert_eq!(count("ana/animales", "entorno = \"no\""), (1, 1));
    assert_eq!(count("ana/animales", "entorno = \"suma\""), (2, 2));
    assert_eq!(count("luis/terrenos", ""), (1, 0));
    assert_eq!(count("luis/terrenos", "entorno = \"suma\""), (2, 1));
    // Un archivo suelto no dice de qué clase es.
    fs::write(root.path().join("rampa.xml"), SCENERY).unwrap();
    assert_eq!(count("rampa.xml", "entorno = \"reemplaza\""), (1, 0));
    let bare = "modelo = \"caja.xml\"\n[[agrega]]\nmodelo = \"rampa.xml\"";
    let error = problem(&root, &catalog, bare);
    assert!(error.contains("no tiene cuerpos") && error.contains("entorno"), "{error}");
}

/// La pose de la principal vale aunque se agreguen cuerpos, y las de los demás también se
/// pueden elegir.
#[test]
fn poses_survive() {
    let (root, catalog) = setup();
    let heights = |pose: &str| {
        let body = format!(
            "modelo = \"ana/animales\"\n{pose}\n[[agrega]]\nmodelo = \"caja.xml\"\n\
             posicion = [3.0, 0.0, 0.5]"
        );
        let mut simulation = load(&root, &catalog, &body).unwrap().build(&catalog).unwrap();
        let view = view(&mut simulation, 0);
        [view.positions[1][2], view.positions[3][2]]
    };
    assert_eq!(heights(""), [1.0, 1.5]);
    assert_eq!(heights("pose = \"alto\""), [2.0, 1.5]);
    assert_eq!(heights("pose = \"caja/alto\""), [1.0, 2.5]);
}

#[test]
fn names_do_not_collide() {
    let (root, catalog) = setup();
    let twice = "modelo = \"ana/animales\"\n[[agrega]]\nmodelo = \"caja.xml\"\n\
                 [[agrega]]\nmodelo = \"caja.xml\"\nposicion = [0.0, 2.0, 0.0]\n";
    let error = problem(&root, &catalog, twice);
    assert!(error.contains("ya hay otro que se llama caja"), "{error}");
    let body =
        format!("{twice}nombre = \"otra\"\n[variacion.objetos]\n\"otra/cuerpo\" = [1, 0, 0]");
    let simulation = load(&root, &catalog, &body).unwrap().build(&catalog).unwrap();
    assert_eq!(
        bodies(&simulation)[3..],
        ["caja/cuerpo", "caja/rueda", "otra/cuerpo", "otra/rueda"]
    );
    assert!(simulation.info().channel("articulacion/otra/eje/angulo").is_ok());

    let broken = "<mujoco><worldbody><body><geom/></body></worldbody></mujoco>";
    fs::write(root.path().join("mal.xml"), broken).unwrap();
    for (extra, expected) in [
        ("modelo = \"caja.xml\"\nnombre = \"a/b\"", "el nombre solo admite"),
        ("modelo = \"caja.xml\"\nnombre = \"\"", "el nombre solo admite"),
        ("modelo = \"caja.xml\"\ntamano = 2", "unknown field `tamano`"),
        ("modelo = \"caja.xml\"\nposicion = [0, nan, 0]", "posicion debe tener valores finitos"),
        ("modelo = \"no-esta.xml\"", "no existe el modelo"),
        ("modelo = \"eva/peces\"", "falta el módulo eva/peces"),
        // MuJoCo solo dice qué está mal, no en cuál de los archivos.
        ("modelo = \"mal.xml\"", "mal.xml: Error: size 0 must be positive"),
    ] {
        let body = format!("modelo = \"ana/animales\"\n[[agrega]]\n{extra}");
        let error = problem(&root, &catalog, &body);
        assert!(error.contains(expected), "{error}");
    }
}

/// Lo que una pieza nombra es siempre suyo, aunque otra tenga algo que se llame igual.
#[test]
fn references_stay_in_their_piece() {
    let (root, catalog) = setup();
    let with = |extra: &str| {
        let inner = "<site name=\"marca\" pos=\"0 0 3\"/><body name=\"cuerpo\"";
        let model = CREATURE.replace("<body name=\"cuerpo\"", inner);
        model.replace("</mujoco>", &format!("{extra}</mujoco>"))
    };
    let body = "modelo = \"principal.xml\"\n[[agrega]]\nmodelo = \"pieza.xml\"\n\
                posicion = [5.0, 0.0, 0.0]\n";
    fs::write(root.path().join("principal.xml"), with("")).unwrap();
    let piece = |extra: &str| fs::write(root.path().join("pieza.xml"), with(extra)).unwrap();

    // Un sensor sobre un sitio del mundo mide el de la pieza, que está 5 m más allá.
    piece("<sensor><framepos name=\"donde\" objtype=\"site\" objname=\"marca\"/></sensor>");
    let [main, path] = ["principal.xml", "pieza.xml"].map(|file| root.path().join(file));
    let added =
        Added { path: &path, name: "pieza", position: [5.0, 0.0, 0.0], surroundings: false };
    let model = Model::from_scene(&main, true, &[added]).unwrap();
    let mut rigid = Mujoco::new(model, 1, 1, None).unwrap();
    let channel = rigid.info().channel("sensor/pieza/donde").unwrap();
    let mut out = [0.0; 3];
    rigid.read(&[channel], &mut out).unwrap();
    assert_eq!(out, [5.0, 0.0, 3.0]);

    // Un contacto con su suelo se va con él. Si pasara al del principal, con este margen
    // descansaría a 40 cm de altura.
    piece("<contact><pair geom1=\"suelo\" geom2=\"forma\" margin=\"0.4\"/></contact>");
    let mut simulation = load(&root, &catalog, body).unwrap().build(&catalog).unwrap();
    simulation.advance(2000).unwrap();
    let height = view(&mut simulation, 0).positions[3][2];
    assert!(height < 0.15, "quedó a {height}");

    // Medir el suelo que se quita no tiene sentido, y no puede pasar a medir otro.
    for extra in [
        "<sensor><distance geom1=\"suelo\" geom2=\"forma\" cutoff=\"1\"/></sensor>",
        "<sensor><distance geom1=\"forma\" geom2=\"suelo\" cutoff=\"1\"/></sensor>",
    ] {
        piece(extra);
        let error = problem(&root, &catalog, body);
        assert!(error.contains("«suelo»") && error.contains("pieza.xml"), "{error}");
        let kept = format!("{body}entorno = \"suma\"");
        load(&root, &catalog, &kept).unwrap().build(&catalog).unwrap();
    }
}

/// Las posiciones de una pose van en el orden de las articulaciones, con ramas y marcos.
#[test]
fn a_pose_moves_every_loose_body() {
    let (root, _) = setup();
    let branches = "<mujoco><worldbody><frame pos='1 0 0'><body name='a'><freejoint/>\
        <geom size='.1'/><body><joint type='ball'/><geom size='.1'/><body><joint/><joint/>\
        <geom size='.1'/></body></body><body><joint type='slide'/><geom size='.1'/></body></body>\
        </frame><body name='m' mocap='true'><geom size='.1'/></body><body name='fijo'>\
        <joint/><geom size='.1'/></body><body name='b'><freejoint/><geom size='.1'/></body>\
        </worldbody><keyframe><key name='k' mpos='7 8 9' qpos='1 2 3 1 0 0 0  1 0 0 0 .1 .2 .3 .4 \
        4 5 6 1 0 0 0'/></keyframe></mujoco>";
    let path = root.path().join("ramas.xml");
    fs::write(&path, branches).unwrap();
    let position = [10.0, 20.0, 30.0];
    let added = Added { path: &path, name: "r", position, surroundings: false };
    let read = |model: Model, pose: &str, prefix: &str| {
        let mut rigid = Mujoco::new(model, 1, 1, Some(pose)).unwrap();
        rigid.reset(0, &Variation::default()).unwrap();
        ["a", "b", "m"].map(|body| {
            let name = format!("cuerpo/{prefix}{body}/posicion");
            let channel = rigid.info().channel(&name).unwrap();
            let mut out = [0.0; 3];
            rigid.read(&[channel], &mut out).unwrap();
            out
        })
    };
    assert_eq!(
        read(Model::from_file(&path).unwrap(), "k", ""),
        [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]]
    );
    let main = root.path().join("caja.xml");
    assert_eq!(
        read(Model::from_scene(&main, true, &[added]).unwrap(), "r/k", "r/"),
        [[11.0, 22.0, 33.0], [14.0, 25.0, 36.0], [17.0, 28.0, 39.0]]
    );
}

/// Una pieza se mueve igual que si estuviera sola, también si está unida a un punto del mundo.
#[test]
fn a_piece_moves_as_if_it_were_alone() {
    let (root, catalog) = setup();
    fs::write(root.path().join("vacio.xml"), "<mujoco><worldbody/></mujoco>").unwrap();
    for joined in [
        "",
        "<connect body1='world' body2='c' anchor='0.3 0.2 1'/>",
        "<connect body1='c' body2='world' anchor='0.3 0 0'/>",
        "<connect body1='c' anchor='0.3 0 0'/>",
        "<weld body1='world' body2='c' relpose='.1 .2 1.1 .9 .1 .2 .3' anchor='.1 0 0'/>",
        "<weld body1='c' body2='world' relpose='.1 .2 -1.1 .9 .1 .2 .3' anchor='.1 0 1'/>",
        "<weld body1='c' relpose='.1 .2 -1.1 .9 .1 .2 .3'/>",
        "<weld body1='c' body2='world'/>",
    ] {
        let model = format!(
            "<mujoco><worldbody><body name='c' pos='0 0 1' euler='20 30 40'><freejoint/>\
             <geom size='.1 .05 .2' type='box'/></body></worldbody>\
             <equality>{joined}</equality></mujoco>"
        );
        fs::write(root.path().join("p.xml"), model).unwrap();
        let run = |body: &str| {
            let mut simulation = load(&root, &catalog, body).unwrap().build(&catalog).unwrap();
            simulation.advance(1000).unwrap();
            view(&mut simulation, 0).positions[0]
        };
        let alone = run("modelo = \"p.xml\"");
        let added = run("modelo = \"vacio.xml\"\n[[agrega]]\nmodelo = \"p.xml\"\n\
                         posicion = [2.0, -1.0, 0.5]");
        for (axis, offset) in [2.0, -1.0, 0.5].into_iter().enumerate() {
            let error = (added[axis] - alone[axis] - offset).abs();
            assert!(error < 1e-4, "{joined}: {added:?} y solo {alone:?}");
        }
    }
}

/// Todos los modelos incluidos se mueven bit a bit igual solos que agregados a una escena vacía
/// con sus mismas opciones.
#[test]
fn the_included_models_do_not_change_when_added() {
    let (root, catalog) = setup();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../modelos");
    for file in fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
        if file.extension().is_none_or(|extension| extension != "xml") {
            continue;
        }
        let text = fs::read_to_string(&file).unwrap();
        let options = text.lines().find(|line| line.trim().starts_with("<option")).unwrap();
        assert!(options.ends_with("/>"), "{}", file.display());
        let empty = format!("<mujoco>{options}<worldbody/></mujoco>");
        fs::write(root.path().join("vacio.xml"), empty).unwrap();
        // Entre comillas simples TOML no interpreta las barras de Windows.
        let run = |model: &str| {
            let body = format!("control = {{ tipo = \"azar\", amplitud = 0.3 }}\n{model}");
            let mut simulation = load(&root, &catalog, &body).unwrap().build(&catalog).unwrap();
            simulation.advance(300).unwrap();
            view(&mut simulation, 0).positions
        };
        let file = file.display();
        let alone = run(&format!("modelo = '{file}'"));
        let added = run(&format!(
            "modelo = \"vacio.xml\"\n[[agrega]]\nmodelo = '{file}'\nnombre = \"p\"\n\
             entorno = \"suma\""
        ));
        assert_eq!(alone, added, "{file}");
    }
}

/// Un módulo puede armar una escena con lo suyo y con otros módulos, pero no con archivos ajenos.
#[test]
fn a_module_adds_only_its_own_files() {
    let (root, _) = setup();
    let modules = root.path().join("modulos");
    let folder = modules.join("ana/animales");
    let manifest = fs::read_to_string(folder.join("modulo.toml")).unwrap();
    let entry = "[[experimento]]\nid = \"e\"\nnombre = \"e\"\narchivo = \"e.toml\"\n";
    fs::write(folder.join("modulo.toml"), manifest + entry).unwrap();
    let check = |added: &str| {
        let text =
            format!("nombre = \"e\"\nmodelo = \"m.xml\"\n[[agrega]]\nmodelo = \"{added}\"\n");
        fs::write(folder.join("e.toml"), text).unwrap();
        let (library, _) = Library::open(&modules);
        let mut catalog = Catalog::builtin();
        catalog.set_library(library);
        check_module(catalog.library().find("ana/animales").unwrap(), &catalog)
    };
    assert_eq!(check("m.xml"), [""; 0]);
    assert_eq!(check("luis/terrenos"), [""; 0]);
    let problems = check("../../../caja.xml");
    assert!(problems[0].contains("sale de la carpeta del módulo"), "{problems:?}");
}

/// Un experimento guardado como texto conserva sus piezas.
#[test]
fn a_scene_survives_being_written() {
    let (root, catalog) = setup();
    let body = "modelo = \"ana/animales\"\npose = \"alto\"\n[[agrega]]\n\
                modelo = \"luis/terrenos\"\nposicion = [1.0, 0.0, 0.0]\n";
    let experiment = load(&root, &catalog, body).unwrap();
    let text = toml::to_string(&experiment).unwrap();
    assert_eq!(toml::from_str::<Experiment>(&text).unwrap(), experiment);
    // Y uno sin piezas se escribe como siempre.
    let plain = load(&root, &catalog, "modelo = \"ana/animales\"").unwrap();
    assert!(!toml::to_string(&plain).unwrap().contains("agrega"));
}
