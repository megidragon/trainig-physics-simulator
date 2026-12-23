//! Usa el panel como lo haría una persona, sin abrir ventanas.
//!
//! Con `CAPTURAS=carpeta` guarda además una imagen de cada paso.

use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};
use serde_json::{Value as Json, json};
use sim_core::{Kind, Layer, LayerContext, Param, ParamKind, Spec, Value, WrenchBatch};
use sim_lab::{Broadcast, Catalog, Experiment, StateStore, machine::CpuBudget};
use sim_panel::{Folders, Panel};

type Window = Harness<'static, Panel>;

fn open(states: &Path) -> Window {
    open_sized(states, [1440.0, 900.0])
}

fn open_sized(states: &Path, size: [f32; 2]) -> Window {
    open_with(states, size, Catalog::builtin())
}

fn open_with(states: &Path, size: [f32; 2], catalog: Catalog) -> Window {
    open_folder(&experiments(), states, size, catalog)
}

/// Una ruta que se puede escribir dentro de un archivo, también en Windows.
fn plain(path: &Path) -> String {
    path.to_str().unwrap().replace('\\', "/")
}

fn experiments() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../experimentos")
}

fn open_folder(experiments: &Path, states: &Path, size: [f32; 2], catalog: Catalog) -> Window {
    let folders = Folders {
        experiments: experiments.to_owned(),
        states: states.to_owned(),
        modules: states.join("modulos"),
        live: states.join("en-vivo"),
    };
    let budget = CpuBudget { allowed: 2, total: 16 };
    Harness::builder()
        .with_size(size)
        .with_theme(egui::Theme::Light)
        .wgpu()
        .build_eframe(|cc| Panel::new(cc, folders, catalog, budget).unwrap())
}

/// Deja correr la interfaz hasta que aparezca algo.
fn wait(window: &mut Window, what: &str, ready: impl Fn(&Window) -> bool) {
    let start = Instant::now();
    while !ready(window) {
        assert!(start.elapsed() < Duration::from_secs(20), "no apareció: {what}");
        std::thread::sleep(Duration::from_millis(10));
        window.step();
    }
    window.step();
}

fn wait_label(window: &mut Window, text: &str) {
    wait(window, text, |w| w.query_all_by_label_contains(text).next().is_some());
}

fn click(window: &mut Window, label: &str) {
    // Puede estar más abajo de lo que se ve.
    window.get_by_label(label).scroll_to_me();
    window.run_steps(3);
    window.get_by_label(label).click();
    window.run_steps(3);
}

fn run_for(window: &mut Window, seconds: f32) {
    let start = Instant::now();
    while start.elapsed().as_secs_f32() < seconds {
        std::thread::sleep(Duration::from_millis(16));
        window.step();
    }
}

fn capture(window: &mut Window, name: &str) -> Vec<u8> {
    let image = window.render().unwrap();
    if let Some(folder) = std::env::var_os("CAPTURAS") {
        image.save(PathBuf::from(folder).join(format!("{name}.png"))).unwrap();
    }
    image.into_raw()
}

fn start(window: &mut Window) {
    click(window, "Iniciar simulación");
    wait_label(window, "⏸ Pausar");
}

#[test]
fn run_save_and_return() {
    let states = tempfile::tempdir().unwrap();
    let mut window = open(states.path());
    window.run_steps(3);
    capture(&mut window, "1-inicio");

    click(&mut window, "Cuadrúpedo al trote");
    start(&mut window);
    run_for(&mut window, 2.0);
    let running = capture(&mut window, "2-en-marcha");
    run_for(&mut window, 0.3);
    assert!(capture(&mut window, "2-en-marcha") != running, "la imagen no cambia");

    click(&mut window, "⏸ Pausar");
    wait_label(&mut window, "▶ Continuar");
    window.get_by_label("Nombre del estado").click();
    window.step();
    window.get_by_label("Nombre del estado").type_text("primer paso");
    window.run_steps(2);
    click(&mut window, "Guardar");
    wait_label(&mut window, "primer paso");
    wait_label(&mut window, "Estado guardado en");
    let saved = StateStore::new(states.path()).list().0.remove(0);
    assert_eq!(saved.name, "primer paso");
    assert!(saved.tick > 300, "avanzó {} ticks en más de dos segundos", saved.tick);

    click(&mut window, "Avanzar");
    let tick = saved.tick + 10;
    let shown = match tick {
        0..1000 => tick.to_string(),
        _ => format!("{}\u{202F}{:03}", tick / 1000, tick % 1000),
    };
    wait_label(&mut window, &shown);
    capture(&mut window, "3-guardado");

    click(&mut window, "Volver aquí");
    wait_label(&mut window, &format!("Estado cargado: tick {}", saved.tick));

    click(&mut window, "Abrir aparte");
    wait_label(&mut window, "Cuadrúpedo al trote 2");
    capture(&mut window, "4-abierto-aparte");
    click(&mut window, "Cerrar Cuadrúpedo al trote 2");
    click(&mut window, "Cerrar Cuadrúpedo al trote");
    wait_label(&mut window, "No hay simulaciones abiertas");

    click(&mut window, "Borrar…");
    click(&mut window, "Borrar");
    wait_label(&mut window, "todavía no tiene estados");
    assert!(StateStore::new(states.path()).list().0.is_empty());
}

#[test]
fn several_experiments_at_once() {
    let states = tempfile::tempdir().unwrap();
    let mut window = open(states.path());
    window.run_steps(2);
    for experiment in ["Humanoide sin entrenar", "Pelotas en el viento", "Péndulo doble"] {
        click(&mut window, experiment);
        start(&mut window);
        run_for(&mut window, 0.8);
        capture(&mut window, &format!("5-{}", &experiment[..4]));
    }
    // Pausar uno no detiene a los demás.
    click(&mut window, "⏸ Pausar");
    wait_label(&mut window, "▶ Continuar");
    assert!(window.query_by_label("▶ Humanoide sin entrenar").is_some());
    click(&mut window, "▶ Humanoide sin entrenar");
    wait_label(&mut window, "⏸ Pausar");
}

#[test]
fn changes_before_starting_are_applied() {
    let states = tempfile::tempdir().unwrap();
    let mut window = open(states.path());
    window.run_steps(2);
    click(&mut window, "Caída libre");
    click(&mut window, "Viento");
    wait_label(&mut window, "modificado");
    window.run_steps(2);
    capture(&mut window, "6-configurar");
    start(&mut window);
    run_for(&mut window, 0.6);
    click(&mut window, "Sin límite");
    run_for(&mut window, 0.6);
    capture(&mut window, "7-caida");
    click(&mut window, "⏸ Pausar");
    wait_label(&mut window, "▶ Continuar");
    click(&mut window, "Guardar");
    wait_label(&mut window, "Estado guardado en");
    let saved = StateStore::new(states.path()).list().0.remove(0);
    assert!(saved.experiment.capas.contains_key("viento"));
    assert!(saved.time > 2.0, "sin límite debería superar el tiempo real: {} s", saved.time);

    click(&mut window, "↺ Reiniciar");
    wait_label(&mut window, "0,00 s");
}

/// Guarda la simulación a la vista y devuelve el experimento que quedó en el archivo.
fn save_and_read(window: &mut Window, states: &Path) -> sim_lab::Experiment {
    click(window, "⏸ Pausar");
    wait_label(window, "▶ Continuar");
    click(window, "Guardar");
    wait_label(window, "Estado guardado en");
    StateStore::new(states).list().0.remove(0).experiment
}

#[test]
fn the_same_layer_can_be_added_twice() {
    let states = tempfile::tempdir().unwrap();
    let mut window = open(states.path());
    window.run_steps(2);
    click(&mut window, "Pelotas en el viento");
    click(&mut window, "Añadir otra igual");
    assert!(window.query_by_label("Viento 2").is_some());
    click(&mut window, "Viento");
    capture(&mut window, "9-dos-vientos");
    start(&mut window);
    let saved = save_and_read(&mut window, states.path());
    let layers: Vec<_> = saved.capas.iter().map(|(n, l)| (n.as_str(), l.kind(n))).collect();
    assert_eq!(layers, [("viento-2", "viento")]);
    assert_eq!(saved.capas["viento-2"].valores.list("velocidad"), [3.0, 0.0, 0.0]);

    // Al desactivar la agregada desaparece; la del archivo se puede volver a activar.
    click(&mut window, "Viento 2");
    assert!(window.query_by_label("Viento 2").is_none());
    click(&mut window, "Viento");
    assert!(window.query_by_label("modificado").is_none());
}

/// Una capa que el panel no conoce, con un parámetro de cada tipo.
fn push() -> Kind<dyn Layer> {
    struct Push(f32);
    impl Layer for Push {
        fn step(&mut self, _: &LayerContext, wrench: &mut WrenchBatch) -> anyhow::Result<()> {
            wrench.values.iter_mut().for_each(|w| w[2] += self.0);
            Ok(())
        }
    }
    let modes = ParamKind::Choice { options: vec!["suave".into(), "brusco".into()] };
    let count = ParamKind::Number { min: Some(1.0), max: Some(9.0), integer: true };
    let spec = Spec {
        id: "autor/prueba:empuje".into(),
        name: "Empuje".into(),
        help: "Empuja hacia arriba".into(),
        params: vec![
            Param::new("fuerza", "Fuerza", ParamKind::POSITIVE).default(2.0).unit("N"),
            Param::new("centro", "Centro", ParamKind::Vector { len: 2 }).default([0.0, 1.5]),
            Param::new("modo", "Modo", modes).default("suave"),
            Param::new("veces", "Veces", count).default(3.0),
            Param::new("activo", "Constante", ParamKind::Switch).default(true),
        ],
    };
    Kind::new(
        spec,
        |params, _| Ok(Box::new(Push(params.number("fuerza") as f32)) as Box<dyn Layer>),
    )
    .unwrap()
}

#[test]
fn a_new_layer_appears_with_its_controls() {
    let states = tempfile::tempdir().unwrap();
    let mut catalog = Catalog::builtin();
    catalog.add_layer(push()).unwrap();
    let mut window = open_with(states.path(), [1440.0, 1100.0], catalog);
    window.run_steps(2);
    click(&mut window, "Caída libre");
    click(&mut window, "Empuje");
    for label in ["Fuerza", "Centro x", "Centro y", "Modo", "Veces", "Constante"] {
        assert!(window.query_all_by_label(label).next().is_some(), "falta {label}");
    }
    window.get_by_role_and_label(Role::CheckBox, "Constante").scroll_to_me();
    window.run_steps(3);
    window.get_by_role_and_label(Role::CheckBox, "Constante").click();
    window.get_by_role_and_label(Role::ComboBox, "Modo").click();
    window.run_steps(3);
    click(&mut window, "brusco");
    capture(&mut window, "10-capa-nueva");
    start(&mut window);
    let saved = save_and_read(&mut window, states.path());
    let layer = &saved.capas["empuje"];
    assert_eq!(layer.kind("empuje"), "autor/prueba:empuje");
    assert_eq!(layer.valores.get("modo"), Some(&Value::from("brusco")));
    assert_eq!(layer.valores.get("activo"), Some(&Value::from(false)));
    assert_eq!(layer.valores.number("veces"), 3.0);
}

/// Con la ventana en su tamaño mínimo, los controles siguen a la vista.
/// Un cerebro que mece el cuerpo, en un puerto libre.
fn serve_brain(delay: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let lines = BufReader::new(stream.try_clone().unwrap()).lines();
            for (turn, line) in lines.map_while(Result::ok).enumerate() {
                let message: Json = serde_json::from_str(&line).unwrap();
                let mut answer =
                    json!({ "tipo": "manifiesto", "interfaz": "cerebro", "version": 1 });
                if message["tipo"] == "paso" {
                    std::thread::sleep(delay);
                    let joints = message["obs"]["articulaciones"].as_object().unwrap().keys();
                    let torque = json!({ "par": 0.4 * (turn as f64 * 0.1).sin() });
                    let action: serde_json::Map<_, _> =
                        joints.map(|joint| (joint.clone(), torque.clone())).collect();
                    answer = json!({ "tipo": "accion", "articulaciones": action });
                }
                if stream.write_all(format!("{answer}\n").as_bytes()).is_err() {
                    break;
                }
            }
        }
    });
    address
}

#[test]
fn a_brain_moves_the_body_and_its_session_is_repeated() {
    let states = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let root = experiments().join("..");
    let text = std::fs::read_to_string(root.join("experimentos/07-cerebro.toml")).unwrap();
    let write = |address: &str| {
        let text = text.replace("..", &plain(&root)).replace("127.0.0.1:8765", address);
        std::fs::write(folder.path().join("cerebro.toml"), text).unwrap();
    };
    // El puerto queda libre: nadie escucha.
    write(&TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string());
    let mut window = open_folder(folder.path(), states.path(), [1440.0, 900.0], Catalog::builtin());
    window.run_steps(3);
    click(&mut window, "Iniciar simulación");
    wait_label(&mut window, "¿está en marcha?");
    wait_label(&mut window, "▶ Continuar");
    wait_label(&mut window, "Cerebro sin conectar");
    capture(&mut window, "8-sin-cerebro");
    click(&mut window, "Cerrar aviso");
    click(&mut window, "Cerrar Cerebro externo");

    write(&serve_brain(Duration::from_millis(30)));
    click(&mut window, "Recargar");
    start(&mut window);
    run_for(&mut window, 2.0);
    wait_label(&mut window, "Se lo espera");
    capture(&mut window, "9-cerebro");
    click(&mut window, "⏸ Pausar");
    click(&mut window, "Guardar");
    wait_label(&mut window, "Estado guardado en");
    let saved = StateStore::new(states.path()).list().0.remove(0);
    assert!(saved.tick > 50, "{}", saved.tick);
    // No se puede volver atrás con un cerebro en marcha.
    assert!(window.query_by_label("Volver aquí").is_none());

    click(&mut window, "Repetir");
    wait_label(&mut window, "Cerebro externo 2");
    wait_label(&mut window, "La grabación terminó");
    wait_label(&mut window, "▶ Continuar");
    wait_label(&mut window, "Repite una grabación");
    capture(&mut window, "10-repeticion");
}

/// Un programa que termina con la prueba, también si falla.
struct Running(std::process::Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// La escena del brazo con su cerebro de ejemplo, de principio a fin.
#[test]
fn a_task_shows_when_it_is_done() {
    let root = experiments().join("..");
    // En Windows, `python3` es un acceso a la tienda aunque Python esté instalado.
    let python = if cfg!(windows) { "python" } else { "python3" };
    let sample = std::process::Command::new(python)
        .arg(root.join("ejemplos/cerebro_brazo.py"))
        .args(["--puerto", "0"])
        .stdout(std::process::Stdio::piped())
        .spawn();
    let Ok(sample) = sample else { return eprintln!("sin Python: no se prueba la tarea") };
    let mut sample = Running(sample);
    let mut output = BufReader::new(sample.0.stdout.take().unwrap());
    let mut first = String::new();
    output.read_line(&mut first).unwrap();
    let address = first.trim().rsplit(' ').next().unwrap();

    let folder = tempfile::tempdir().unwrap();
    let text = std::fs::read_to_string(root.join("experimentos/08-llevar.toml")).unwrap();
    let text = text.replace("..", &plain(&root)).replace("127.0.0.1:8765", address);
    // En un equipo cargado, un segundo no alcanza para que el panel llegue a mostrarlo.
    let text = text.replace("tras_lograrlo = 1", "tras_lograrlo = 4");
    std::fs::write(folder.path().join("llevar.toml"), text).unwrap();
    let states = tempfile::tempdir().unwrap();
    let mut window = open_folder(folder.path(), states.path(), [1440.0, 900.0], Catalog::builtin());
    window.run_steps(3);
    wait_label(&mut window, "Llevar un objeto: tarea");
    start(&mut window);
    wait_label(&mut window, "Logrado");
    let is = |w: &Window, text: &str| w.query_all_by_label(text).next().is_some();
    assert!(is(&window, "no") && !is(&window, "sí") && is(&window, "ninguno todavía"));
    run_for(&mut window, 2.2);
    capture(&mut window, "11-llevando");
    wait(&mut window, "que se logre", |w| is(w, "sí"));
    run_for(&mut window, 0.5);
    capture(&mut window, "12-logrado");
    // Empieza otro intento solo, y queda anotado.
    wait(&mut window, "el segundo intento", |w| is(w, "1 de 1 (100 %)"));
    assert!(is(&window, "no"));
    run_for(&mut window, 1.0);
    capture(&mut window, "13-otro-intento");
}

#[test]
fn fits_in_the_smallest_window() {
    let states = tempfile::tempdir().unwrap();
    let mut window = open_sized(states.path(), [1000.0, 640.0]);
    window.run_steps(2);
    click(&mut window, "Humanoide sin entrenar");
    start(&mut window);
    run_for(&mut window, 0.5);
    capture(&mut window, "8-ventana-chica");
    for label in ["⏸ Pausar", "↺ Reiniciar", "Sin límite", "Encuadrar", "Iniciar simulación"]
    {
        let place = window.get_by_label(label).rect();
        assert!(
            place.min.x >= 0.0 && place.max.x <= 1000.0 && place.max.y <= 640.0,
            "{label}: {place}"
        );
    }
}

/// De no tenerlo a verlo en marcha, sin tocar archivos.
#[test]
fn a_module_is_imported_and_started() {
    let states = tempfile::tempdir().unwrap();
    let mut window = open(states.path());
    window.run_steps(2);
    let is = |w: &Window, text: &str| w.query_all_by_label_contains(text).next().is_some();
    let name = "Se endereza solo";
    assert!(!is(&window, name));
    let write = |window: &mut Window, text: &str| {
        let field = window.get_by_role(Role::TextInput);
        field.focus();
        field.type_text(text);
        window.run_steps(2);
    };
    click(&mut window, "Módulos…");
    wait_label(&mut window, "Ninguno todavía");
    write(&mut window, "/no/existe");
    click(&mut window, "Revisar");
    wait_label(&mut window, "no existe /no/existe");
    click(&mut window, "Cerrar");

    click(&mut window, "Módulos…");
    let example = experiments().join("../ejemplos/modulo").canonicalize().unwrap();
    write(&mut window, example.to_str().unwrap());
    click(&mut window, "Revisar");
    wait_label(&mut window, "No contiene código");
    capture(&mut window, "14-revisar-modulo");
    assert!(is(&window, "ejemplo/tentetieso 1.0.0, licencia Apache-2.0"));
    assert!(!states.path().join("modulos/ejemplo").exists());
    click(&mut window, "Instalar");
    wait_label(&mut window, "Empieza volcado de lado");
    assert!(states.path().join("modulos/ejemplo/tentetieso/modulo.toml").is_file());

    start(&mut window);
    run_for(&mut window, 2.0);
    capture(&mut window, "15-modulo-en-marcha");
    assert!(is(&window, "⏸ Pausar"));

    click(&mut window, "Módulos…");
    click(&mut window, "Quitar…");
    click(&mut window, "Quitar");
    wait_label(&mut window, "Ninguno todavía");
    capture(&mut window, "16-modulo-quitado");
    assert!(!states.path().join("modulos/ejemplo").exists());
}

/// Cuántos puntos de la escena tienen ese color dominante.
fn count_color(image: &[u8], channel: usize) -> usize {
    let strong = |p: &&[u8; 4]| {
        let others = (0..3).filter(|&c| c != channel).map(|c| p[c]).max().unwrap();
        p[channel] > 60 && p[channel] as u32 > others as u32 * 3
    };
    image.as_chunks::<4>().0.iter().filter(strong).count()
}

#[test]
fn meshes_terrains_and_tendons_are_drawn() {
    // Una hoja plegada, que se ve de los dos lados, sobre una loma y colgada de un cable.
    let scene = |group: u32| {
        format!(
            r#"<mujoco><asset>
            <mesh name="hoja" vertex="-.4 0 -.3  0 .1 -.3  .4 0 -.3  0 0 .3" face="0 1 3 1 2 3"
              inertia="shell"/>
            <hfield name="loma" nrow="3" ncol="3" size="1 1 .3 .1" elevation="0 0 0 0 1 0 0 0 0"/>
            </asset><worldbody><light pos="0 0 3"/>
            <geom type="hfield" hfield="loma" rgba="0 0 1 1" group="{group}"/>
            <site name="techo" pos="0 0 2"/>
            <body pos="0 0 1"><joint type="hinge" axis="0 0 1" damping="0"/>
            <geom type="mesh" mesh="hoja" rgba="1 0 0 1" group="{group}" mass="1"/>
            <site name="borde" pos="0 0 .3"/></body>
            <body pos="0 0 1"><geom size=".02" rgba="1 1 1 1" mass="1"/></body></worldbody>
            <tendon><spatial width=".03" rgba="0 1 0 1" group="{group}">
            <site site="techo"/><site site="borde"/></spatial></tendon></mujoco>"#
        )
    };
    let (folder, states) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    for (name, group) in [("visible", 0), ("oculto", 4)] {
        std::fs::write(folder.path().join(format!("{name}.xml")), scene(group)).unwrap();
        let text = format!("nombre = \"{name}\"\nmodelo = \"{name}.xml\"\nmundos = 4");
        std::fs::write(folder.path().join(format!("{name}.toml")), text).unwrap();
    }
    let size = [1440.0, 900.0];
    let mut window = open_folder(folder.path(), states.path(), size, Catalog::builtin());
    window.run_steps(2);
    let mut colors = |name: &str| {
        click(&mut window, name);
        start(&mut window);
        run_for(&mut window, 0.5);
        let image = capture(&mut window, &format!("17-{name}"));
        [0, 1, 2].map(|c| count_color(&image, c))
    };
    // Ida y vuelta entre un modelo con mallas y otro sin nada que dibujar.
    let shown = colors("visible");
    let hidden = colors("oculto");
    assert!(shown.iter().all(|&n| n > 300), "se ven {shown:?} puntos");
    assert!(hidden.iter().all(|&n| n == 0), "se ven {hidden:?} puntos");
}

#[test]
fn an_arm_with_muscles() {
    let states = tempfile::tempdir().unwrap();
    let mut window = open(states.path());
    window.run_steps(2);
    click(&mut window, "Brazo con músculos");
    start(&mut window);
    run_for(&mut window, 1.6);
    capture(&mut window, "18-musculos");
    run_for(&mut window, 1.0);
    let image = capture(&mut window, "19-musculos");
    let muscle = |p: &&[u8; 4]| p[0] > 70 && p[0] as u32 > p[1] as u32 * 2;
    let count = image.as_chunks::<4>().0.iter().filter(muscle).count();
    assert!(count > 500, "los músculos ocupan {count} puntos");
}

/// Lo que simula otro programa aparece solo, se puede mirar, y se sigue viendo cuando ese
/// programa pasa a otro experimento.
#[test]
fn watch_another_program() {
    let states = tempfile::tempdir().unwrap();
    let mut window = open(states.path());
    window.run_steps(3);
    assert!(window.query_by_label("En marcha").is_none());

    let (stop, stopped) = std::sync::mpsc::channel::<()>();
    let folder = states.path().join("en-vivo");
    let other = std::thread::spawn(move || {
        let catalog = Catalog::builtin();
        for file in ["05-cuadrupedo.toml", "03-pendulo.toml"].iter().cycle() {
            let experiment = Experiment::load(&experiments().join(file), &catalog).unwrap();
            let mut simulation = experiment.build(&catalog).unwrap();
            let mut live = Broadcast::new(&folder, "alumno_1", &experiment).unwrap();
            while simulation.time() < 3.0 {
                simulation.advance(5).unwrap();
                live.show(&mut simulation).unwrap();
                match stopped.recv_timeout(Duration::from_millis(10)) {
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    _ => return,
                }
            }
        }
    });
    wait_label(&mut window, "En marcha");
    window.get_by_label_contains("alumno_1").click();
    wait_label(&mut window, "En vivo");
    run_for(&mut window, 0.5);
    let before = capture(&mut window, "en-vivo");
    run_for(&mut window, 0.3);
    assert!(capture(&mut window, "en-vivo") != before, "la imagen no cambia");
    // Solo se mira: no hay con qué moverla ni guardarla.
    for control in ["⏸ Pausar", "Avanzar", "Guardar"] {
        assert!(window.query_by_label(control).is_none(), "ofrece {control}");
    }

    // El péndulo nunca toca nada. Está en otra parte, y la cámara lo busca.
    wait(&mut window, "el otro experimento", |w| w.query_by_label("0").is_some());
    run_for(&mut window, 0.3);
    let image = capture(&mut window, "en-vivo-otro");
    let scene = image.chunks(1440 * 4).skip(60).take(740).flat_map(|row| &row[310 * 4..1110 * 4]);
    let scene: Vec<u8> = scene.copied().collect();
    let colorful = |p: &&[u8; 4]| p[..3].iter().max().unwrap() - p[..3].iter().min().unwrap() > 60;
    let count = scene.as_chunks::<4>().0.iter().filter(colorful).count();
    assert!(count > 300, "el péndulo ocupa {count} puntos");

    stop.send(()).unwrap();
    other.join().unwrap();
    wait_label(&mut window, "Esperando a que siga…");
}
