//! Cambiar la masa o la fricción de un mundo da lo mismo que cambiarlas en el modelo.

use std::fs;

use sim_core::{Channel, RigidBackend, Variation};
use sim_rigid::{Model, Mujoco};

/// Un cuerpo suelto con un brazo motorizado, un tendón con tope y un vecino que choca.
fn model(mass: f64, friction: f64) -> Model {
    let xml = format!(
        r#"<mujoco>
<option timestep="0.002"/>
<default><geom friction="{} {} {}"/></default>
<worldbody>
  <geom type="plane" size="0 0 .1"/>
  <body name="torso" pos="0 0 .3"><freejoint/>
    <geom type="box" size=".2 .1 .05" mass="{}"/>
    <body name="brazo" pos=".2 0 0"><joint name="codo" axis="0 1 0" damping=".1" armature=".01"/>
      <geom type="capsule" fromto="0 0 0 .3 0 0" size=".03" mass="{}"/>
      <body name="punta" pos=".3 0 0"><joint name="punta" axis="0 1 0" stiffness="2"/>
        <geom type="sphere" size=".05" mass="{}"/></body></body></body>
  <body name="vecino" pos=".1 0 .6"><freejoint/><geom type="sphere" size=".08" mass="{}"/></body>
</worldbody>
<tendon><fixed name="tope" limited="true" range="-.5 .5"><joint joint="codo" coef="1"/>
  <joint joint="punta" coef="-1"/></fixed></tendon>
<actuator><motor name="codo" joint="codo" gear="3"/><position name="punta" joint="punta" kp="5"/></actuator>
<sensor><accelerometer site="s"/></sensor>
</mujoco>"#,
        0.8 * friction,
        0.01 * friction,
        0.001 * friction,
        3.0 * mass,
        0.5 * mass,
        0.2 * mass,
        0.7 * mass,
    )
    .replace("<geom type=\"box\"", "<site name=\"s\"/><geom type=\"box\"");
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("m.xml");
    fs::write(&path, xml).unwrap();
    Model::from_file(&path).unwrap()
}

/// El recorrido y todo lo que se siente en cada mundo, bit a bit.
fn run(mut m: Mujoco) -> Vec<Vec<u32>> {
    let worlds = m.info().worlds;
    m.reset(5, &Variation::default()).unwrap();
    let channels: Vec<Channel> = m.info().channels().iter().map(|c| c.channel).collect();
    let width: usize = channels.iter().map(|c| c.len).sum();
    let mut rows = vec![0.0; worlds * width];
    let mut out = vec![Vec::new(); worlds];
    for i in 0..150 {
        m.set_controls(&[(i as f32 * 0.1).sin(), 0.4].repeat(worlds));
        m.step(10).unwrap();
        m.read(&channels, &mut rows).unwrap();
        for (out, row) in out.iter_mut().zip(rows.chunks_exact(width)) {
            assert!(row.iter().all(|v| v.is_finite()));
            out.extend(row.iter().map(|v| v.to_bits()));
        }
    }
    assert_eq!(m.unstable_worlds(), 0);
    out
}

/// Potencias de dos: multiplican sin redondear, así que tiene que coincidir todo.
#[test]
fn a_varied_world_matches_a_model_with_those_values() {
    let cases = [(1.0, 1.0), (2.0, 1.0), (1.0, 0.25), (0.5, 2.0)];
    let (mass, friction): (Vec<_>, Vec<_>) = cases.into_iter().unzip();
    for threads in [1, 3] {
        let base = Mujoco::new(model(1.0, 1.0), cases.len(), threads, None).unwrap();
        let varied = run(base.with_physics(&mass, &friction).unwrap());
        for ((mass, friction), world) in cases.into_iter().zip(&varied) {
            let own = run(Mujoco::new(model(mass, friction), 1, 1, None).unwrap());
            assert!(own[0] == *world, "masa × {mass}, fricción × {friction}");
        }
        assert!(varied[0] != varied[1] && varied[0] != varied[2]);
    }
}

#[test]
fn rejects_factors_without_meaning() {
    for (mass, friction) in [(&[1.0][..], &[1.0, 1.0][..]), (&[1.0, 0.0], &[1.0, 1.0])] {
        let m = Mujoco::new(model(1.0, 1.0), 2, 1, None).unwrap();
        assert!(m.with_physics(mass, friction).is_err());
    }
}
