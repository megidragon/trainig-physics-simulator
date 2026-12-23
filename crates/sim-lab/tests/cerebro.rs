//! Un cerebro en otro programa mueve un cuerpo. Aquí el cerebro es un servidor de ensayo.

use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Stdio},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use sim_core::Simulation;
use sim_lab::{
    Catalog, Command, Experiment, Pace, Session, StateStore, Status, open_recording, open_state,
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Atiende en un puerto libre, una conexión tras otra. Sin respuesta, corta.
fn serve(mut answer: impl FnMut(&Value) -> Option<Value> + Send + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            for line in BufReader::new(stream.try_clone().unwrap()).lines() {
                let Ok(line) = line else { break };
                let Some(answer) = answer(&serde_json::from_str(&line).unwrap()) else { break };
                if stream.write_all(format!("{answer}\n").as_bytes()).is_err() {
                    break;
                }
            }
        }
    });
    address
}

/// Un cerebro con memoria: lo que ordena depende de lo que siente y de lo que lleva vivido.
struct Mind {
    lived: Arc<AtomicU32>,
    saved: Arc<AtomicU32>,
}

impl Mind {
    fn new(lived: u32) -> Self {
        Self { lived: Arc::new(lived.into()), saved: Arc::default() }
    }

    fn answer(&self, message: &Value) -> Value {
        match message["tipo"].as_str().unwrap() {
            "hola" => json!({ "tipo": "manifiesto", "interfaz": "cerebro", "version": 1 }),
            "paso" => {
                assert_eq!(message["dt_ms"].as_u64(), Some(20));
                let time = self.lived.fetch_add(1, SeqCst) as f64;
                let joints = message["obs"]["articulaciones"].as_object().unwrap().iter();
                let action = joints.enumerate().map(|(i, (name, feels))| {
                    let angle = feels["angulo"].as_f64().unwrap();
                    let torque = 0.6 * (0.2 * time + i as f64).sin() - 0.4 * angle;
                    (name.clone(), json!({ "par": torque }))
                });
                json!({
                    "tipo": "accion", "articulaciones": action.collect::<serde_json::Map<_, _>>()
                })
            }
            "guardar" => {
                let name = message["nombre"].as_str().unwrap();
                assert!(name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)));
                self.saved.store(self.lived.load(SeqCst), SeqCst);
                json!({ "tipo": "ok" })
            }
            "adios" => json!({ "tipo": "ok" }),
            other => panic!("{other}"),
        }
    }
}

fn experiment(address: &str) -> Experiment {
    let path = root().join("experimentos/07-cerebro.toml");
    let mut e = Experiment::load(&path, &Catalog::builtin()).unwrap();
    e.control.valores.set("direccion", address);
    e
}

fn build(address: &str) -> Simulation {
    experiment(address).build(&Catalog::builtin()).unwrap()
}

/// El cuerpo, bit por bit.
fn body(simulation: &Simulation) -> Vec<u8> {
    simulation.save(String::new()).section("base").unwrap().to_vec()
}

fn error(address: &str) -> String {
    format!("{:#}", build(address).advance(20).unwrap_err())
}

#[test]
fn a_minute_with_a_brain_repeats_exactly_without_it() {
    let mind = Mind::new(0);
    let lived = mind.lived.clone();
    let address = serve(move |m| Some(mind.answer(m)));
    let e = experiment(&address);
    let mut s = e.build(&Catalog::builtin()).unwrap();
    let still = body(&s);
    s.advance(12_000).unwrap();
    assert_eq!((s.time().round(), s.unstable_worlds()), (60.0, 0));
    let expected = body(&s);
    assert!(expected != still);

    let folder = tempfile::tempdir().unwrap();
    let saved = StateStore::new(folder.path()).save("un minuto", &e, &mut s).unwrap();
    assert!(saved.note.unwrap().contains("se guardó"));
    let turns = lived.load(SeqCst);
    assert_eq!(turns, 3000);

    let (_, mut again) = open_recording(&saved.path, &Catalog::builtin()).unwrap();
    assert_eq!(again.tick(), 0);
    // El reparto de las llamadas no influye.
    for ticks in [1, 5, 994, 11_000] {
        again.advance(ticks).unwrap();
    }
    assert!(body(&again) == expected);
    assert_eq!(lived.load(SeqCst), turns, "la repetición usó el cerebro");
    assert_eq!(again.run(10, Duration::ZERO).unwrap(), 0);
    assert!(again.finished());
}

#[test]
fn a_slow_brain_does_not_change_the_result() {
    let run = |delays: &'static [u64], patience: Duration| {
        let mind = Mind::new(0);
        let mut turn = 0;
        let mut s = build(&serve(move |m| {
            turn += 1;
            std::thread::sleep(Duration::from_millis(delays[turn % delays.len()]));
            Some(mind.answer(m))
        }));
        let mut waits = 0;
        while s.tick() < 400 {
            waits += u32::from(s.run(400 - s.tick() as u32, patience).unwrap() == 0);
        }
        (body(&s), waits)
    };
    let (fast, _) = run(&[0], Duration::MAX);
    let (slow, waits) = run(&[0, 25, 3, 0, 12], Duration::from_millis(2));
    assert!(waits > 10, "{waits}");
    assert!(fast == slow);
}

/// El estado incluye el turno a medias, y el cerebro se guarda en el mismo instante.
#[test]
fn continues_from_a_saved_state() {
    let folder = tempfile::tempdir().unwrap();
    let store = StateStore::new(folder.path());
    for tick in [0, 1, 402, 404] {
        let mind = Mind::new(0);
        let saved = mind.saved.clone();
        let e = experiment(&serve(move |m| Some(mind.answer(m))));
        let mut s = e.build(&Catalog::builtin()).unwrap();
        s.advance(tick).unwrap();
        let state = store.save("mitad", &e, &mut s).unwrap();
        s.advance(300).unwrap();
        let expected = s.save(String::new());

        // Otro cerebro, con lo que aquel había guardado, en la dirección que diga el estado.
        let (mut e, _) = open_state(&state.path, &Catalog::builtin()).unwrap();
        let mind = Mind::new(saved.load(SeqCst));
        e.control.valores.set("direccion", serve(move |m| Some(mind.answer(m))).as_str());
        let mut other = e.build(&Catalog::builtin()).unwrap();
        other.restore(&sim_core::Snapshot::read(&state.path).unwrap()).unwrap();
        other.advance(300).unwrap();
        assert!(other.save(String::new()) == expected, "desde el tick {tick}");

        // La grabación abarca las dos partes.
        let state = store.save("final", &e, &mut other).unwrap();
        let (_, mut again) = open_recording(&state.path, &Catalog::builtin()).unwrap();
        again.advance(tick + 300).unwrap();
        assert!(body(&again) == body(&other));
    }
}

#[test]
fn a_lost_connection_can_be_resumed() {
    let mind = Mind::new(0);
    let mut messages = 0;
    let address = serve(move |m| {
        messages += 1;
        (messages % 30 != 0).then(|| mind.answer(m))
    });
    let mut s = build(&address);
    let mut cuts = 0;
    while s.tick() < 400 {
        let before = s.tick();
        if let Err(error) = s.run(400 - before as u32, Duration::MAX) {
            assert!(format!("{error:#}").contains("cerró la conexión"), "{error:#}");
            assert!(s.control_status().unwrap().contains("sin conectar"));
            cuts += 1;
        }
    }
    assert!(cuts >= 3);
    let mind = Mind::new(0);
    let mut whole = build(&serve(move |m| Some(mind.answer(m))));
    whole.advance(400).unwrap();
    assert!(body(&s) == body(&whole));
}

#[test]
fn problems_are_explained() {
    let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    assert!(error(&nobody).contains("¿está en marcha?"));
    assert!(error("cerebro").contains("no es una dirección"));
    assert!(error(&serve(|_| Some(json!({ "hola": 1 })))).contains("no es un cerebro"));

    let hello = |m: &Value| (m["tipo"] == "hola").then(|| Mind::new(0).answer(m));
    let refuses = move |m: &Value| {
        hello(m).or(Some(json!({ "tipo": "error", "mensaje": "campo desconocido: cabeza" })))
    };
    assert!(error(&serve(refuses)).contains("respondió: campo desconocido: cabeza"));
    let forgets = move |m: &Value| {
        hello(m).or(Some(json!({ "tipo": "accion", "articulaciones": { "codo_I": {} } })))
    };
    assert!(error(&serve(forgets)).contains("falta "));

    let newer = |m: &Value| {
        let mut answer = Mind::new(0).answer(m);
        if m["tipo"] == "hola" {
            answer["version"] = 2.into();
        }
        Some(answer)
    };
    let mut s = build(&serve(newer));
    s.advance(20).unwrap();
    assert!(s.control_status().unwrap().contains("versión 2 del protocolo"));

    let mut e = experiment(&nobody);
    e.mundos = 2;
    let error = format!("{:#}", e.build(&Catalog::builtin()).err().unwrap());
    assert!(error.contains("mundos = 1"), "{error}");
}

fn until(session: &Session, what: &str, ready: impl Fn(&Status) -> bool) {
    let start = Instant::now();
    while !ready(&session.status()) {
        assert!(start.elapsed() < Duration::from_secs(10), "no ocurrió: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Un cerebro que no contesta no puede trabar el panel.
#[test]
fn a_session_attends_while_the_brain_is_silent() {
    let folder = tempfile::tempdir().unwrap();
    let mut messages = 0;
    let e = experiment(&serve(move |m| {
        messages += 1;
        if messages > 20 {
            std::thread::sleep(Duration::from_secs(60));
        }
        Some(Mind::new(0).answer(m))
    }));
    let s = e.build(&Catalog::builtin()).unwrap();
    let session = Session::start(e, s, StateStore::new(folder.path()), || {}).unwrap();
    session.send(Command::Pace(Pace::Free));
    session.send(Command::Play);
    let waiting = |s: &Status| s.control.as_ref().is_some_and(|c| c.starts_with("Esperando"));
    until(&session, "la espera", waiting);
    let tick = session.status().tick;
    assert!(tick > 0);
    let start = Instant::now();
    session.send(Command::Pause);
    until(&session, "la pausa", |s| !s.running);
    session.send(Command::Step(50));
    session.send(Command::Watch(vec![]));
    until(&session, "el cambio de vista", |s| s.views.is_empty());
    assert_eq!(session.status().tick, tick);
    drop(session);
    assert!(start.elapsed() < Duration::from_secs(1), "tardó {:?}", start.elapsed());
}

#[test]
fn a_session_does_not_go_back_but_starts_again() {
    let folder = tempfile::tempdir().unwrap();
    let mind = Mind::new(0);
    let e = experiment(&serve(move |m| Some(mind.answer(m))));
    let s = e.build(&Catalog::builtin()).unwrap();
    let session = Session::start(e, s, StateStore::new(folder.path()), || {}).unwrap();
    session.send(Command::Step(101));
    session.send(Command::Save("aquí".into()));
    until(&session, "el guardado", |s| s.saves == 1);
    until(&session, "los pasos", |s| s.tick == 101);
    let path = folder.path().join("cerebro-externo/aquí.simestado");
    session.send(Command::Return(path));
    let refused =
        |s: &Status| s.notices.back().is_some_and(|n| n.error && n.text.contains("volver atrás"));
    until(&session, "la negativa", refused);
    assert_eq!(session.status().tick, 101);
    session.send(Command::Reset);
    session.send(Command::Step(40));
    until(&session, "el reinicio", |s| s.tick == 40);
}

/// Al terminar sola, la sesión publica dónde quedó y que está en pausa.
#[test]
fn a_recording_ends_in_pause() {
    let folder = tempfile::tempdir().unwrap();
    let store = StateStore::new(folder.path());
    let mind = Mind::new(0);
    let e = experiment(&serve(move |m| Some(mind.answer(m))));
    let mut s = e.build(&Catalog::builtin()).unwrap();
    s.advance(100).unwrap();
    let saved = store.save("cien", &e, &mut s).unwrap();
    let (e, s) = open_recording(&saved.path, &Catalog::builtin()).unwrap();
    let session = Session::start(e, s, store, || {}).unwrap();
    session.send(Command::Pace(Pace::Free));
    session.send(Command::Play);
    until(&session, "el final", |s| !s.running && s.tick == 100);
    assert!(session.status().notices.back().unwrap().text.contains("terminó"));
}

/// Un cerebro de `ejemplos/`, en marcha en un puerto libre.
struct Sample {
    process: Child,
    address: String,
    /// Si se suelta, el ejemplo no puede escribir más y termina.
    _output: BufReader<ChildStdout>,
}

impl Sample {
    fn start(file: &str) -> Option<Self> {
        // En Windows, `python3` es un acceso a la tienda aunque Python esté instalado.
        let python = if cfg!(windows) { "python" } else { "python3" };
        let process = std::process::Command::new(python)
            .arg(root().join("ejemplos").join(file))
            .args(["--puerto", "0"])
            .stdout(Stdio::piped())
            .spawn();
        let Ok(mut process) = process else {
            eprintln!("sin Python: no se prueba {file}");
            return None;
        };
        let mut output = BufReader::new(process.stdout.take().unwrap());
        let mut first = String::new();
        output.read_line(&mut first).unwrap();
        let address = first.trim().rsplit(' ').next().unwrap().to_owned();
        Some(Self { process, address, _output: output })
    }
}

impl Drop for Sample {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// El ejemplo que se ofrece a quien quiera escribir su propio cerebro.
#[test]
fn the_sample_brain_works() {
    let Some(sample) = Sample::start("cerebro_minimo.py") else { return };
    build(&sample.address).advance(1000).unwrap();
}

/// «Llevar un cubo», con ese cerebro.
fn repeating(address: &str) -> Experiment {
    let path = root().join("experimentos/08-llevar.toml");
    let mut e = Experiment::load(&path, &Catalog::builtin()).unwrap();
    e.control.valores.set("direccion", address);
    e
}

/// Lo mismo, una sola vez y con el cubo en su lugar.
fn carry(address: &str) -> Experiment {
    let mut e = repeating(address);
    e.intentos = None;
    e.variacion.objetos.clear();
    e
}

/// Distancia del cubo a su destino, y si se logró.
fn outcome(s: &mut Simulation) -> (f32, bool) {
    let [_, distance, _, done] = s.measure().unwrap()[..] else { panic!("faltan medidas") };
    (distance, done == 1.0)
}

/// La tarea se puede hacer con lo que ese cuerpo siente y mueve.
#[test]
fn the_arm_can_carry_the_cube() {
    let Some(sample) = Sample::start("cerebro_brazo.py") else { return };
    let e = carry(&sample.address);
    let mut s = e.build(&Catalog::builtin()).unwrap();
    let (far, done) = outcome(&mut s);
    assert!(far > 0.1 && !done);
    // En el aire, sobre la bandeja: todavía no vale.
    s.advance(1500).unwrap();
    assert!(!outcome(&mut s).1);
    s.advance(2500).unwrap();
    let expected = outcome(&mut s);
    assert!(expected.0 < 0.04 && expected.1, "{expected:?}");
    assert_eq!(s.unstable_worlds(), 0);

    let folder = tempfile::tempdir().unwrap();
    let saved = StateStore::new(folder.path()).save("logrado", &e, &mut s).unwrap();
    let (_, mut again) = open_recording(&saved.path, &Catalog::builtin()).unwrap();
    again.advance(4000).unwrap();
    assert_eq!(outcome(&mut again), expected);

    // Otro intento, con el mismo cerebro.
    s.reset().unwrap();
    assert!(!outcome(&mut s).1);
    s.advance(4000).unwrap();
    assert_eq!(outcome(&mut s), expected);
}

/// Con el mismo cerebro, sin que nadie intervenga, y se puede repetir sin él.
#[test]
fn the_arm_repeats_the_task() {
    let Some(sample) = Sample::start("cerebro_brazo.py") else { return };
    let e = repeating(&sample.address);
    let mut s = e.build(&Catalog::builtin()).unwrap();
    s.advance(12_000).unwrap();
    let tally = s.attempts().unwrap().tally();
    assert!(tally.finished >= 3 && tally.achieved >= 2, "{tally:?}");

    let folder = tempfile::tempdir().unwrap();
    let saved = StateStore::new(folder.path()).save("varios", &e, &mut s).unwrap();
    let (_, mut again) = open_recording(&saved.path, &Catalog::builtin()).unwrap();
    for ticks in [1, 2998, 7, 8994] {
        again.advance(ticks).unwrap();
    }
    assert!(body(&again) == body(&s));
    assert_eq!(again.attempts().unwrap().tally(), tally);
}

/// Al cerebro se le avisa de cada comienzo, también si el estado se guardó justo ahí.
#[test]
fn a_new_attempt_is_announced() {
    let start = || {
        let announced = Arc::new(AtomicU32::new(0));
        let count = announced.clone();
        let mind = Mind::new(0);
        let address = serve(move |m| {
            count.fetch_add((m["empieza"] == true) as u32, SeqCst);
            Some(mind.answer(m))
        });
        let mut e = repeating(&address);
        e.intentos.as_mut().unwrap().segundos = 0.1;
        (announced, e)
    };
    let (announced, e) = start();
    let mut s = e.build(&Catalog::builtin()).unwrap();
    // El turno del tick 250 ya se preguntó, y es el primero del sexto intento.
    s.advance(251).unwrap();
    assert_eq!(s.attempts().unwrap().current(0).number, 5);
    let state = s.save(String::new());
    drop(s);
    assert_eq!(announced.load(SeqCst), 6);

    let (announced, e) = start();
    let mut s = e.build(&Catalog::builtin()).unwrap();
    s.restore(&state).unwrap();
    s.advance(20).unwrap();
    drop(s);
    assert_eq!(announced.load(SeqCst), 1);
}

/// Medir es mirar: no cambia nada. Y moviéndose al azar no aparece un éxito falso.
#[test]
fn measuring_does_not_change_the_scene() {
    let mut e = carry("");
    e.mundos = 16;
    e.control = sim_lab::ControlConfig { tipo: "azar".into(), valores: Default::default() };
    e.complete(&Catalog::builtin()).unwrap();
    let [mut looked, mut alone] = [0, 1].map(|_| e.build(&Catalog::builtin()).unwrap());
    alone.advance(1000).unwrap();
    for _ in 0..100 {
        looked.advance(10).unwrap();
        let measured = looked.measure().unwrap();
        assert_eq!(measured.len(), 16 * 4);
        assert!(measured.iter().all(|v| v.is_finite()));
        assert!(measured.chunks(4).all(|world| world[3] == 0.0));
    }
    assert!(body(&looked) == body(&alone));
    assert_eq!(looked.measure().unwrap(), alone.measure().unwrap());
}

/// Sin moverse no se logra, y lo que mide la escena se puede sentir.
#[test]
fn a_measure_reaches_the_brain() {
    let sweet = |radius: f64, clearance: f64| {
        let tasted = Arc::new(AtomicU32::new(0));
        let taste = tasted.clone();
        let mind = Mind::new(0);
        let address = serve(move |m| {
            if m["tipo"] != "paso" {
                return Some(mind.answer(m));
            }
            taste.fetch_add((m["obs"]["gusto"]["dulce"] == 1.0) as u32, SeqCst);
            assert!(m["obs"]["tacto"][2]["presion"].is_number());
            // Los dedos abiertos y el brazo quieto en el aire.
            let still = |par: f64| json!({ "par": par });
            Some(json!({ "tipo": "accion", "articulaciones": {
                "hombro_D": still(0.13), "codo_D": still(0.11),
                "muneca_D": still(0.0), "dedos_mano_D": still(-0.5),
            } }))
        });
        let mut e = carry(&address);
        let task = e.medidas.get_mut("tarea").unwrap();
        task.valores.set("radio", radius);
        task.valores.set("separacion", clearance);
        let mut s = e.build(&Catalog::builtin()).unwrap();
        s.advance(500).unwrap();
        assert_eq!(outcome(&mut s).1, radius > 0.5);
        drop(s);
        tasted.load(SeqCst)
    };
    assert_eq!(sweet(0.04, 0.08), 0);
    // Con un radio enorme ya está logrado desde que el cubo se apoya.
    let turns = sweet(1.0, 0.0);
    assert!(turns > 40, "{turns} de 50 turnos");
}
