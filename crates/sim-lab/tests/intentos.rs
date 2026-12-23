//! Una tarea que se repite: cada mundo vuelve a empezar por su cuenta.

mod comun;

use comun::experiment;
use sim_core::{Simulation, WorldView};
use sim_lab::{AttemptsConfig, Catalog, ControlConfig, Experiment, LayerConfig};

/// El brazo se mueve al azar y el aire lo frena. Que se logre depende de dónde cae el cubo,
/// así que los mundos dejan de ir a la par.
fn chance(worlds: usize, threads: usize) -> Experiment {
    let mut e = experiment("08-llevar.toml");
    (e.mundos, e.hilos) = (worlds, threads);
    e.control = ControlConfig { tipo: "azar".into(), valores: Default::default() };
    // Los intentos se revisan con cada decisión del control.
    e.control.valores.set("periodo", 0.02);
    e.capas.insert("viento".into(), LayerConfig::default());
    e.variacion.objetos.insert("cubo".into(), [0.03, 0.01, 0.0]);
    let task = e.medidas.get_mut("tarea").unwrap();
    task.valores.set("radio", 0.16);
    task.valores.set("separacion", 0.0);
    let logro = "medida/tarea/logrado".into();
    e.intentos = Some(AttemptsConfig { logro, segundos: 0.2, tras_lograrlo: 0.02 });
    e.complete(&Catalog::builtin()).unwrap();
    e
}

fn build(e: &Experiment) -> Simulation {
    e.build(&Catalog::builtin()).unwrap()
}

#[test]
fn the_result_does_not_depend_on_threads_or_pauses() {
    let mut whole = build(&chance(12, 1));
    whole.advance(1000).unwrap();
    let tally = whole.attempts().unwrap().tally();
    assert!(tally.achieved > 20 && tally.finished - tally.achieved > 20, "{tally:?}");
    assert!(tally.recent == 100 && tally.recent_achieved < 100);
    let numbers: Vec<_> =
        (0..12).map(|world| whole.attempts().unwrap().current(world).number).collect();
    assert!(numbers.iter().any(|n| *n != numbers[0]), "{numbers:?}");

    let e = chance(12, 4);
    let mut first = build(&e);
    for ticks in [3, 400, 60] {
        first.advance(ticks).unwrap();
    }
    let mut second = build(&e);
    second.advance(123).unwrap();
    second.restore(&first.save(String::new())).unwrap();
    second.advance(1000 - 463).unwrap();
    assert!(second.save(String::new()) == whole.save(String::new()));

    // Y desde el principio, otra vez lo mismo.
    second.reset().unwrap();
    assert_eq!(second.attempts().unwrap().tally(), Default::default());
    second.advance(1000).unwrap();
    assert!(second.save(String::new()) == whole.save(String::new()));
}

/// Lo que le pasa a un mundo no depende de los demás.
#[test]
fn each_world_is_on_its_own() {
    let [mut alone, mut many] = [1, 9].map(|worlds| build(&chance(worlds, 2)));
    let mut views = [WorldView::default(), WorldView::default()];
    for _ in 0..10 {
        alone.advance(100).unwrap();
        many.advance(100).unwrap();
        alone.view(0, &mut views[0]);
        many.view(0, &mut views[1]);
        assert_eq!(views[0].positions, views[1].positions);
    }
    assert_eq!(alone.attempts().unwrap().current(0), many.attempts().unwrap().current(0));
}

/// Un estado con intentos no se puede cargar sin ellos, ni al revés.
#[test]
fn a_state_belongs_to_its_kind() {
    let mut e = chance(2, 1);
    let mut repeats = build(&e);
    e.intentos = None;
    let mut once = build(&e);
    let states = [repeats.save(String::new()), once.save(String::new())];
    assert!(repeats.restore(&states[1]).is_err());
    assert!(once.restore(&states[0]).is_err());
    assert!([repeats.save(String::new()), once.save(String::new())] == states);
}
