//! Reproducibilidad, y estados que continúan como si no se hubiera parado.

mod comun;

use std::time::{Duration, Instant};

use comun::{experiment, folder};
use sim_core::{Snapshot, WorldView};
use sim_lab::{
    Catalog, Command, Experiment, Pace, Session, StateStore, list_experiments, open_state,
};

/// Los que no dependen de otro programa. Los cerebros tienen sus pruebas aparte.
fn all() -> Vec<Experiment> {
    let list: Vec<_> = list_experiments(&folder(), &Catalog::builtin())
        .unwrap()
        .into_iter()
        .map(Result::unwrap)
        .filter(|e| !e.has_brain())
        .collect();
    assert!(list.len() >= 6);
    list
}

/// Compara bit a bit. La igualdad de `f64` daría por iguales a 0 y −0.
fn state(e: &Experiment, chunks: &[u32]) -> Snapshot {
    let mut s = e.build(&Catalog::builtin()).unwrap();
    for &ticks in chunks {
        s.advance(ticks).unwrap();
    }
    s.save(String::new())
}

#[test]
fn same_result_with_any_threads_and_chunks() {
    for mut e in all() {
        e.mundos = 16;
        e.hilos = 1;
        let reference = state(&e, &[300]);
        for (threads, chunks) in [(3, vec![300]), (8, vec![1; 300]), (2, vec![7, 193, 100])] {
            e.hilos = threads;
            assert!(state(&e, &chunks) == reference, "{}, {threads} hilos", e.nombre);
        }
    }
}

#[test]
fn seed_changes_the_result() {
    let mut e = experiment("06-humanoide.toml");
    e.mundos = 2;
    let first = state(&e, &[50]);
    e.semilla += 1;
    assert!(state(&e, &[50]).section("base").unwrap() != first.section("base").unwrap());
}

#[test]
fn saving_and_continuing_equals_not_stopping() {
    let folder = tempfile::tempdir().unwrap();
    let store = StateStore::new(folder.path());
    for mut e in all() {
        e.mundos = e.mundos.min(8);
        let mut s = e.build(&Catalog::builtin()).unwrap();
        // 251 no es múltiplo del intervalo de control: guarda a mitad de una orden.
        s.advance(251).unwrap();
        let path = store.save("mitad", &e, &mut s).unwrap().path;
        s.advance(300).unwrap();
        let reference = s.save(String::new());

        let (loaded, mut resumed) = open_state(&path, &Catalog::builtin()).unwrap();
        assert_eq!(loaded, e);
        assert_eq!(resumed.tick(), 251);
        resumed.advance(300).unwrap();
        assert!(resumed.save(String::new()) == reference, "{} no continúa igual", e.nombre);

        // También al volver atrás en la misma simulación.
        s.restore(&Snapshot::read(&path).unwrap()).unwrap();
        s.advance(300).unwrap();
        assert!(s.save(String::new()) == reference, "{} no vuelve igual", e.nombre);
    }
    let (states, problems) = store.list();
    assert_eq!((states.len(), problems.len()), (all().len(), 0));
}

#[test]
fn repeated_names_never_overwrite() {
    let folder = tempfile::tempdir().unwrap();
    let store = StateStore::new(folder.path());
    let e = experiment("01-caida.toml");
    let mut s = e.build(&Catalog::builtin()).unwrap();
    let first = store.save("igual", &e, &mut s).unwrap().path;
    let second = store.save("igual", &e, &mut s).unwrap().path;
    assert_ne!(first, second);
    let names: Vec<_> = store.list().0.into_iter().map(|s| s.name).collect();
    assert!(names.contains(&"igual".to_owned()) && names.contains(&"igual (2)".to_owned()));
}

#[test]
fn rejects_foreign_states_without_touching_the_simulation() {
    let fall = experiment("01-caida.toml").build(&Catalog::builtin()).unwrap().save(String::new());
    let calm = {
        let mut e = experiment("04-viento.toml");
        e.capas.clear();
        e.build(&Catalog::builtin()).unwrap().save(String::new())
    };
    let mut s = experiment("04-viento.toml").build(&Catalog::builtin()).unwrap();
    s.advance(10).unwrap();
    let before = s.save(String::new());
    assert!(s.restore(&fall).unwrap_err().to_string().contains("otro modelo"));
    assert!(s.restore(&calm).unwrap_err().to_string().contains("capas"));
    assert!(s.save(String::new()) == before);
}

#[test]
fn watching_does_not_change_the_result() {
    let mut e = experiment("06-humanoide.toml");
    e.mundos = 4;
    let reference = state(&e, &[200]);
    let mut s = e.build(&Catalog::builtin()).unwrap();
    let mut view = WorldView::default();
    for tick in 0..200 {
        s.advance(1).unwrap();
        s.view(tick % 4, &mut view);
    }
    assert!(s.save(String::new()) == reference);
}

/// Requisito C1: ritmo, pausas y visor no alteran la física.
#[test]
fn pace_does_not_change_the_result() {
    let folder = tempfile::tempdir().unwrap();
    let store = StateStore::new(folder.path());
    let mut e = experiment("05-cuadrupedo.toml");
    e.mundos = 4;
    let session =
        Session::start(e.clone(), e.build(&Catalog::builtin()).unwrap(), store.clone(), || {})
            .unwrap();
    session.send(Command::Watch(vec![0, 3]));
    for pace in [Pace::Speed(0.5), Pace::Speed(4.0), Pace::Free, Pace::Speed(1.0)] {
        session.send(Command::Pace(pace));
        session.send(Command::Play);
        std::thread::sleep(Duration::from_millis(120));
        session.send(Command::Pause);
        session.send(Command::Step(3));
    }
    session.send(Command::Save("fin".into()));
    wait(|| session.status().saves == 1);
    let saved = &store.list().0[0];
    assert!(saved.tick > 100, "avanzó solo {} ticks", saved.tick);
    let mut s = e.build(&Catalog::builtin()).unwrap();
    s.advance(saved.tick as u32).unwrap();
    let expected = s.save(String::new());
    assert!(Snapshot::read(&saved.path).unwrap().sections == expected.sections);
}

#[test]
fn session_keeps_the_requested_pace() {
    let e = experiment("01-caida.toml");
    let folder = tempfile::tempdir().unwrap();
    let store = StateStore::new(folder.path());
    let session =
        Session::start(e.clone(), e.build(&Catalog::builtin()).unwrap(), store, || {}).unwrap();
    for speed in [0.5, 3.0] {
        session.send(Command::Reset);
        session.send(Command::Pace(Pace::Speed(speed)));
        session.send(Command::Play);
        std::thread::sleep(Duration::from_millis(800));
        session.send(Command::Pause);
        wait(|| !session.status().running && session.status().tick > 0);
        let ratio = session.status().time / 0.8 / speed;
        assert!((0.9..1.1).contains(&ratio), "a {speed}x logró {ratio:.2} de lo pedido");
    }
    let tick = session.status().tick;
    session.send(Command::Step(5));
    wait(|| session.status().tick != tick);
    assert_eq!(session.status().tick, tick + 5);
}

#[test]
fn session_returns_to_a_state_and_reports_errors() {
    let e = experiment("03-pendulo.toml");
    let folder = tempfile::tempdir().unwrap();
    let store = StateStore::new(folder.path());
    let session =
        Session::start(e.clone(), e.build(&Catalog::builtin()).unwrap(), store.clone(), || {})
            .unwrap();
    session.send(Command::Step(100));
    session.send(Command::Save("cien".into()));
    session.send(Command::Step(400));
    wait(|| session.status().tick == 500);
    session.send(Command::Return(store.list().0[0].path.clone()));
    wait(|| session.status().tick == 100);

    let mut other = e.clone();
    other.mundos = 3;
    let path =
        store.save("otro", &other, &mut other.build(&Catalog::builtin()).unwrap()).unwrap().path;
    session.send(Command::Return(path));
    wait(|| session.status().notices.back().is_some_and(|n| n.error));
    assert_eq!(session.status().tick, 100);
}

/// Un estado guardado antes de que existiera un parámetro sigue siendo del mismo experimento.
#[test]
fn session_returns_to_a_state_without_the_newer_parameters() {
    let e = experiment("04-viento.toml");
    let folder = tempfile::tempdir().unwrap();
    let store = StateStore::new(folder.path());
    let mut s = e.build(&Catalog::builtin()).unwrap();
    s.advance(40).unwrap();
    let path = store.save("antiguo", &e, &mut s).unwrap().path;
    let mut old = Snapshot::read(&path).unwrap();
    let mut meta: serde_json::Value = serde_json::from_str(&old.meta).unwrap();
    let wind = meta["experimento"]["capas"]["viento"].as_object_mut().unwrap();
    wind.retain(|name, _| ["velocidad", "densidad", "arrastre"].contains(&name.as_str()));
    old.meta = meta.to_string();
    old.write(&path).unwrap();

    assert!(store.list().0[0].experiment.is_compatible(&e));
    let session =
        Session::start(e.clone(), e.build(&Catalog::builtin()).unwrap(), store, || {}).unwrap();
    session.send(Command::Return(path));
    wait(|| session.status().tick == 40);
}

fn wait(mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(10), "no ocurrió lo esperado");
        std::thread::sleep(Duration::from_millis(5));
    }
}
