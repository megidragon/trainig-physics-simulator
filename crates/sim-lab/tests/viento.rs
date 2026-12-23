//! Perfil, espectro y estados del viento variable.
mod comun;

use sim_core::{Body, BodyBatch, Geom, LayerContext, RigidInfo, Shape, WrenchBatch};
use sim_lab::Catalog;
use std::f64::consts::{PI, TAU};

fn spheres(worlds: usize) -> RigidInfo {
    RigidInfo {
        worlds,
        dt: 0.02,
        bodies: vec![Body { mass: 100., movable: true, ..Default::default() }],
        geoms: vec![Geom {
            body: 0,
            shape: Shape::Sphere,
            size: [1., 0., 0.],
            offset: [0.; 3],
            rotation: [1., 0., 0., 0.],
            color: [1.; 4],
            visible: true,
        }],
        ..Default::default()
    }
}

#[test]
fn longitudinal_dryden_spectrum_in_still_air() {
    // Cada mundo da un periodograma independiente. Deducimos la velocidad de
    // la fuerza sobre una esfera quieta, con densidad 2 y coeficiente 1.
    const N: usize = 512;
    const WORLDS: usize = 1024;
    let info = spheres(WORLDS);
    let kind = sim_air::wind();
    let mut params = kind.spec().defaults().unwrap();
    params.set("turbulencia", 1.);
    params.set("escala", 0.2);
    params.set("densidad", 2.);
    params.set("arrastre", 1.);
    let mut layer = kind.build(&params, &info).unwrap();
    let bodies = BodyBatch::new(WORLDS, 1);
    let mut forces = WrenchBatch::new(WORLDS, 1);
    let mut samples = vec![[0.; N]; WORLDS];
    for tick in 0..N + 100 {
        let ctx =
            LayerContext { tick: tick as u64, dt: info.dt, seed: 42, info: &info, bodies: &bodies };
        forces.clear();
        layer.step(&ctx, &mut forces).unwrap();
        if tick >= 100 {
            for (row, w) in samples.iter_mut().zip(&forces.values) {
                let f = f64::from(w[0]);
                row[tick - 100] = f.signum() * (f.abs() / PI).sqrt();
            }
        }
    }
    for bin in [1, 4, 8, 16, 32, 64, 128, 240] {
        let angle = TAU * f64::from(bin) / N as f64;
        let wave: Vec<_> = (0..N).map(|k| (angle * k as f64).sin_cos()).collect();
        let mut power = 0.;
        for row in &samples {
            let (mut real, mut imag) = (0., 0.);
            for (v, (s, c)) in row.iter().zip(&wave) {
                real += v * c;
                imag += v * s;
            }
            power += real * real + imag * imag;
        }
        power /= (N * WORLDS) as f64;
        // La autocovarianza de Dryden es exp(-V |t| / L). El peso triangular
        // cuenta los pares de muestras separados por k en una ventana finita.
        let theory = 1.
            + 2. * (1..N)
                .map(|k| {
                    let k = k as f64;
                    (1. - k / N as f64) * (-k * info.dt / 0.2).exp() * (angle * k).cos()
                })
                .sum::<f64>();
        println!("bin {bin}: {power:.5} frente a {theory:.5}");
        assert!((power / theory - 1.).abs() < 0.12);
    }
}

#[test]
fn profile_and_gust_follow_height_and_time() {
    let info = spheres(3);
    let mut bodies = BodyBatch::new(3, 1);
    bodies.com[1][2] = 1.;
    bodies.com[2][2] = 4.;
    let kind = sim_air::wind();
    let mut params = kind.spec().defaults().unwrap();
    params.set("velocidad", [4., 0., 0.]);
    for (name, value) in [
        ("altura", 4.),
        ("exponente", 0.5),
        ("rafaga", 2.),
        ("frecuencia", 1e6),
        ("duracion", 0.08),
        ("densidad", 2.),
        ("arrastre", 1.),
    ] {
        params.set(name, value);
    }
    let mut layer = kind.build(&params, &info).unwrap();
    let mut forces = WrenchBatch::new(3, 1);
    for (tick, pulse) in [0., 1., 2., 1., 0.].into_iter().enumerate() {
        forces.clear();
        layer
            .step(
                &LayerContext {
                    tick: tick as u64,
                    dt: info.dt,
                    seed: 1,
                    info: &info,
                    bodies: &bodies,
                },
                &mut forces,
            )
            .unwrap();
        for (w, base) in forces.values.iter().zip([0., 2., 4.]) {
            assert!(((f64::from(w[0]) / PI).sqrt() - base - pulse).abs() < 1e-5);
        }
    }
    let state = layer.save();
    layer.restart(1);
    let changed = layer.save();
    assert_eq!(&changed[..16], &state[..16]);
    assert_eq!(&changed[16..32], &[0; 16]);
    assert!(layer.restore(&state[..15]).is_err());
    assert_eq!(layer.save(), changed);
}

#[test]
fn restarting_mid_gust_replays_exactly() {
    let mut sim = comun::experiment("10-rafagas.toml").build(&Catalog::builtin()).unwrap();
    sim.advance(350).unwrap();
    let saved = sim.save(String::new());
    sim.advance(900).unwrap();
    let end = sim.save(String::new());
    sim.restore(&saved).unwrap();
    sim.advance(900).unwrap();
    assert_eq!(sim.save(String::new()), end);
    assert_eq!(sim.unstable_worlds(), 0);
}
