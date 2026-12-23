use std::path::Path;

use sim_core::{RigidBackend, Variation, WorldView, WrenchBatch};
use sim_rigid::{Model, Mujoco};

fn balls(worlds: usize) -> Mujoco {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../modelos/pelotas.xml");
    let mut m = Mujoco::new(Model::from_file(&path).unwrap(), worlds, 2, None).unwrap();
    m.reset(0, &Variation::default()).unwrap();
    m
}

/// De esto dependen todas las capas: cada mundo recibe su propia fuerza.
#[test]
fn each_world_gets_its_own_force() {
    let mut m = balls(8);
    let bodies = m.info().bodies.len();
    let mut wrench = WrenchBatch::new(8, bodies);
    for world in 0..8 {
        wrench.values[world * bodies + 1][0] = world as f32 * 0.5;
    }
    m.set_wrenches(&wrench);
    m.step(100).unwrap();
    let mut view = WorldView::default();
    for world in 0..8 {
        m.view(world, &mut view);
        let expected = world as f64 * 0.5 / m.info().bodies[1].mass * 100.0 * m.info().dt;
        assert!((view.velocity[0] - expected).abs() < 1e-9, "mundo {world}: {:?}", view.velocity);
    }
}

/// Las velocidades que reciben las capas coinciden con el movimiento real de los cuerpos.
#[test]
fn body_velocities_match_displacement() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../modelos/humanoide.xml");
    let mut m = Mujoco::new(Model::from_file(&path).unwrap(), 2, 1, None).unwrap();
    m.reset(3, &Variation { position: 0.1, velocity: 2.0, ..Default::default() }).unwrap();
    m.track_bodies().unwrap();
    m.step(20).unwrap();
    let before = m.bodies().clone();
    m.step(1).unwrap();
    let after = m.bodies();
    let dt = m.info().dt as f32;
    let mut fastest = 0.0f32;
    for i in 0..before.com.len() {
        for k in 0..3 {
            let moved = (after.com[i][k] - before.com[i][k]) / dt;
            let mean = 0.5 * (after.linear[i][k] + before.linear[i][k]);
            fastest = fastest.max(mean.abs());
            assert!((moved - mean).abs() < 0.08, "cuerpo {i}, eje {k}: {moved} contra {mean}");
        }
    }
    assert!(fastest > 0.5, "la prueba necesita movimiento: {fastest}");
}

#[test]
fn reports_a_broken_model() {
    let error = Model::from_file(Path::new("no-existe.xml")).err().unwrap();
    assert!(error.to_string().contains("no existe"));
    assert!(Model::from_blob(b"esto no es un modelo").is_err());
}
