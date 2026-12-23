//! Lo que el cuerpo siente coincide con lo que ocurre, y leerlo no cambia nada.

use std::path::Path;

use sim_core::{Channel, RigidBackend, Variation, WorldView};
use sim_rigid::{Model, Mujoco};

fn open(model: &str, worlds: usize) -> Mujoco {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../modelos").join(model);
    let mut m = Mujoco::new(Model::from_file(&path).unwrap(), worlds, 2, None).unwrap();
    m.reset(5, &Variation { position: 0.05, velocity: 0.5, ..Default::default() }).unwrap();
    m
}

fn read(m: &mut Mujoco, world: usize, name: &str) -> Vec<f32> {
    let channel = m.info().channel(name).unwrap();
    let mut out = vec![f32::NAN; m.info().worlds * channel.len];
    m.read(&[channel], &mut out).unwrap();
    out[world * channel.len..][..channel.len].into()
}

/// Leer calcula fuerzas, y eso modifica datos internos del motor: no deben guardarse.
#[test]
fn reading_does_not_change_the_simulation() {
    let run = |sense: bool| {
        let mut m = open("humanoide.xml", 3);
        let channels: Vec<Channel> = m.info().channels().iter().map(|c| c.channel).collect();
        let width: usize = channels.iter().map(|c| c.len).sum();
        let mut out = vec![0.0; 3 * width];
        m.set_controls(&[0.4; 63]);
        for _ in 0..60 {
            if sense {
                m.read(&channels, &mut out).unwrap();
                assert!(out.iter().all(|v| v.is_finite()));
            }
            m.step(4).unwrap();
        }
        m.save().iter().map(|v| v.to_bits()).collect::<Vec<_>>()
    };
    assert!(run(true) == run(false));
}

#[test]
fn channels_match_the_motion() {
    let mut m = open("humanoide.xml", 2);
    m.set_controls(&[0.2; 42]);
    m.step(20).unwrap();
    let dt = m.info().dt as f32;
    for (position, velocity) in [
        ("articulacion/knee_left/angulo", "articulacion/knee_left/velocidad"),
        ("cuerpo/hand_right/posicion", "cuerpo/hand_right/velocidad"),
        ("musculo/elbow_right/largo", "musculo/elbow_right/velocidad"),
    ] {
        let (before, speed_before) = (read(&mut m, 1, position), read(&mut m, 1, velocity));
        m.step(1).unwrap();
        let (after, speed_after) = (read(&mut m, 1, position), read(&mut m, 1, velocity));
        for i in 0..before.len() {
            let moved = (after[i] - before[i]) / dt;
            let (low, high) =
                (speed_before[i].min(speed_after[i]), speed_before[i].max(speed_after[i]));
            let slack = 0.05 * (1.0 + high.abs().max(low.abs()));
            assert!(moved > low - slack && moved < high + slack, "{velocity}: {moved}");
        }
    }
    // La fuerza de estos motores es su orden: la palanca va aparte, en el modelo.
    assert!((read(&mut m, 0, "musculo/elbow_right/fuerza")[0] - 0.2).abs() < 1e-6);
}

/// Un acelerómetro marca cero al caer y la gravedad al apoyarse.
#[test]
fn feels_gravity_and_weight() {
    let mut m = open("caida.xml", 1);
    let names: Vec<_> = m.info().bodies[1..].iter().map(|b| b.name.clone()).collect();
    m.step(10).unwrap();
    for name in &names {
        let g = read(&mut m, 0, &format!("cuerpo/{name}/aceleracion_propia"));
        assert!(g.iter().all(|a| a.abs() < 1e-3), "{name} cayendo: {g:?}");
        assert_eq!(read(&mut m, 0, &format!("cuerpo/{name}/contacto")), [0.0]);
    }
    m.step(8000).unwrap();
    let mut settled = 0;
    let mut view = WorldView::default();
    m.view(0, &mut view);
    for (i, name) in names.iter().enumerate() {
        let speed = read(&mut m, 0, &format!("cuerpo/{name}/velocidad"));
        if speed.iter().any(|v| v.abs() > 1e-3) {
            continue;
        }
        settled += 1;
        let g = read(&mut m, 0, &format!("cuerpo/{name}/aceleracion_propia"));
        let g = g.iter().map(|a| a * a).sum::<f32>().sqrt();
        assert!((g - 9.81).abs() < 0.02, "{name} apoyado: {g}");
        let weight = m.info().bodies[i + 1].mass as f32 * 9.81;
        let contact = read(&mut m, 0, &format!("cuerpo/{name}/contacto"))[0];
        assert!((contact - weight).abs() < 0.03 * weight, "{name}: {contact} contra {weight}");
    }
    assert!(settled >= 2, "la prueba necesita cuerpos quietos");
}

/// Volver a empezar en un mundo no toca los demás, y el cubo aparece en otro lugar.
#[test]
fn a_world_restarts_alone() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../modelos/brazo.xml");
    let mut m = Mujoco::new(Model::from_file(&path).unwrap(), 3, 2, Some("listo")).unwrap();
    let cube = m.info().joints.iter().position(|joint| joint.name == "cubo").unwrap();
    let variation = Variation { objects: vec![(cube, [0.02, 0.01, 0.0])], ..Default::default() };
    let world = |m: &Mujoco, i: usize| {
        let state = m.save();
        state.chunks(state.len() / 3).nth(i).unwrap().to_vec()
    };
    let place = |m: &mut Mujoco, i| read(m, i, "cuerpo/cubo/posicion");

    m.reset(5, &variation).unwrap();
    let start = world(&m, 1);
    let first = place(&mut m, 1);
    assert_ne!(first, place(&mut m, 2));
    m.step(50).unwrap();
    let others = [world(&m, 0), world(&m, 2)];

    m.restart(&[(1, 1)], 5, &variation).unwrap();
    let second = place(&mut m, 1);
    assert!([world(&m, 0), world(&m, 2)] == others);
    assert_ne!(first, second);
    for (axis, reach) in [0.02, 0.01, 0.0].into_iter().enumerate() {
        let center = [0.25, -0.2, 0.625][axis];
        assert!((second[axis] - center).abs() <= reach + 1e-6, "{second:?}");
    }
    // El mismo intento empieza siempre igual.
    m.restart(&[(1, 0)], 5, &variation).unwrap();
    assert!(world(&m, 1) == start);
}
