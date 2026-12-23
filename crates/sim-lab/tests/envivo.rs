//! Mirar una simulación que mueve otro programa.

mod comun;

use std::time::{Duration, Instant};

use comun::experiment;
use sim_core::WorldView;
use sim_lab::{Broadcast, Catalog, Command, Session, list_live};

fn wait(what: &str, ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(20), "no pasó: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Quien mira ve lo mismo que hay en la simulación, y mostrarla no la cambia.
#[test]
fn watching_shows_the_truth_and_changes_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let e = experiment("05-cuadrupedo.toml");
    let mut alone = e.build(&Catalog::builtin()).unwrap();
    alone.advance(400).unwrap();

    let mut shown = e.build(&Catalog::builtin()).unwrap();
    assert!(list_live(folder.path()).is_empty());
    let mut live = Broadcast::new(folder.path(), "alumno_1", &e).unwrap();
    live.show(&mut shown).unwrap();
    let found = list_live(folder.path());
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].name.as_str(), &found[0].experiment.nombre), ("alumno_1", &e.nombre));
    let session = Session::watch(found[0].clone(), Catalog::builtin(), || {}).unwrap();
    for _ in 0..400 {
        shown.advance(1).unwrap();
        live.show(&mut shown).unwrap();
    }
    assert!(alone.save(String::new()) == shown.save(String::new()));

    std::thread::sleep(Broadcast::PERIOD);
    live.show(&mut shown).unwrap();
    wait("llega el último cuadro", || session.status().tick == 400);
    let mut view = WorldView::default();
    shown.view(0, &mut view);
    let status = session.status();
    assert_eq!(status.views[0].positions, view.positions);
    assert_eq!(status.views[0].rotations, view.rotations);
    assert_eq!(status.info.geoms.len(), view.positions.len());
    assert_eq!(status.time, shown.time());
}

/// Las órdenes de quien mira no llegan a ningún lado, y se nota cuando se detiene.
#[test]
fn a_watcher_cannot_command_and_notices_the_end() {
    let folder = tempfile::tempdir().unwrap();
    let e = experiment("03-pendulo.toml");
    let mut simulation = e.build(&Catalog::builtin()).unwrap();
    simulation.advance(10).unwrap();
    let mut live = Broadcast::new(folder.path(), "uno", &e).unwrap();
    live.show(&mut simulation).unwrap();
    let session = Session::watch(list_live(folder.path()).remove(0), Catalog::builtin(), || {});
    let session = session.unwrap();
    session.send(Command::Reset);
    session.send(Command::Step(500));
    wait("se ve", || session.status().running);
    assert_eq!(session.status().tick, 10);
    drop(live);
    wait("se detiene", || !session.status().running);
    assert_eq!(session.status().tick, 10);
}

/// Un nombre no puede salirse de la carpeta.
#[test]
fn names_stay_in_the_folder() {
    let folder = tempfile::tempdir().unwrap();
    let e = experiment("03-pendulo.toml");
    for name in ["", "../fuera", "a/b", "c:d"] {
        assert!(Broadcast::new(folder.path(), name, &e).is_err(), "acepta {name:?}");
    }
}
