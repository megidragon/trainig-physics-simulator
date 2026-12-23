//! Usa el panel como lo haría una persona, sin abrir ventanas.
//!
//! Con `CAPTURAS=carpeta` guarda además una imagen de cada paso.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use egui_kittest::{Harness, kittest::Queryable};
use sim_lab::{StateStore, machine::CpuBudget};
use sim_panel::{Folders, Panel};

type Window = Harness<'static, Panel>;

fn open(states: &Path) -> Window {
    open_sized(states, [1440.0, 900.0])
}

fn open_sized(states: &Path, size: [f32; 2]) -> Window {
    let folders = Folders {
        experiments: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../experimentos"),
        states: states.to_owned(),
    };
    let budget = CpuBudget { allowed: 2, total: 16 };
    Harness::builder()
        .with_size(size)
        .with_theme(egui::Theme::Light)
        .wgpu()
        .build_eframe(|cc| Panel::new(cc, folders, budget).unwrap())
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
    wait_label(&mut window, &format!("{}", saved.tick + 10));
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
    assert!(saved.experiment.capas.viento.is_some());
    assert!(saved.time > 2.0, "sin límite debería superar el tiempo real: {} s", saved.time);

    click(&mut window, "↺ Reiniciar");
    wait_label(&mut window, "0,00 s");
}

/// Con la ventana en su tamaño mínimo, los controles siguen a la vista.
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
