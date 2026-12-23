//! Flotación, energía y velocidad límite con la capa de agua y la base de MuJoCo.

mod comun;

use std::f64::consts::PI;

use comun::experiment;
use sim_core::{Simulation, WorldView};
use sim_lab::Catalog;

const G: f64 = 9.81;
const WATER: f64 = 1000.0;
const R: f64 = 0.1;

/// Una sola forma, sin fondo ni paredes, con la superficie en z = 0.
fn submerged(geom: &str, density: f64, dt: f64) -> Simulation {
    let dir = tempfile::tempdir().unwrap();
    let mut e = experiment("09-agua.toml");
    e.modelo = dir.path().join("cuerpo.xml");
    std::fs::write(
        &e.modelo,
        format!(
            r#"
        <mujoco>
          <option timestep="{dt}"/>
          <worldbody>
            <body pos="0 0 -0.5">
              <freejoint/>
              <geom {geom} density="{density}"/>
            </body>
          </worldbody>
        </mujoco>"#
        ),
    )
    .unwrap();
    e.mundos = 1;
    e.variacion = Default::default();
    let water = &mut e.capas.get_mut("agua").unwrap().valores;
    water.set("nivel", 0.0);
    water.set("corriente", [0.0; 3]);
    e.build(&Catalog::builtin()).unwrap()
}

fn sphere(density: f64, dt: f64) -> Simulation {
    submerged(&format!(r#"type="sphere" size="{R}""#), density, dt)
}

#[test]
fn archimedes_sets_the_draft() {
    // De los 20 cm de altura de la caja deben quedar sumergidos 5, 10 y 15 cm.
    for density in [250.0, 500.0, 750.0] {
        let mut s = submerged(r#"type="box" size="0.2 0.2 0.1""#, density, 0.002);
        let expected = 0.1 - 0.2 * density / WATER;
        let mut v = WorldView::default();
        s.advance(2000).unwrap();
        s.view(0, &mut v);
        assert!((v.com[2] - expected).abs() < 1e-4, "{} contra {expected}", v.com[2]);
        assert!(v.velocity[2].abs() < 1e-4);
        assert_eq!(s.unstable_worlds(), 0);
    }
}

#[test]
fn sphere_sinks_at_terminal_speed() {
    // Peso menos empuje = ½ ρ Cd A v².
    let density = 1800.0;
    let volume = 4.0 * PI * R.powi(3) / 3.0;
    let terminal = (2.0 * (density - WATER) * G * volume / (WATER * 0.47 * PI * R * R)).sqrt();
    let mut s = sphere(density, 0.002);
    let mut v = WorldView::default();
    for _ in 0..2 {
        s.advance(1500).unwrap();
        s.view(0, &mut v);
        assert!((v.velocity[2] + terminal).abs() < 0.001 * terminal, "{:?}", v.velocity);
    }
}

#[test]
fn a_light_sphere_rises_without_gaining_energy() {
    // Integral del volumen del casquete desde la superficie hasta el fondo de la
    // esfera, más el volumen entero por la profundidad cuando está cubierta.
    let energy = |v: &WorldView| {
        let h = (R - v.com[2]).clamp(0.0, 2.0 * R);
        let cap = PI * h.powi(3) * (R / 3.0 - h / 12.0);
        let full = 4.0 * PI * R.powi(3) / 3.0 * (-R - v.com[2]).max(0.0);
        v.kinetic_energy + v.potential_energy + WATER * G * (cap + full)
    };
    for density in [1.0, 100.0, 500.0] {
        for dt in [0.001, 0.005] {
            let mut s = sphere(density, dt);
            let mut v = WorldView::default();
            s.view(0, &mut v);
            let initial = energy(&v);
            let mut previous = initial;
            for _ in 0..(3.0 / dt) as u32 {
                s.advance(1).unwrap();
                s.view(0, &mut v);
                let now = energy(&v);
                assert!(now <= previous + 1e-8, "{} s: {previous} → {now}", s.time());
                assert!(v.velocity[2] >= -1e-5, "invirtió el movimiento a los {} s", s.time());
                previous = now;
            }
            let h = R - v.com[2];
            let fraction = h * h * (3.0 * R - h) / (4.0 * R.powi(3));
            assert!((fraction - density / WATER).abs() < 1e-4, "{density} kg/m³: {fraction}");
            assert!(previous < 0.1 * initial);
            assert_eq!(s.unstable_worlds(), 0);
        }
    }
}

#[test]
fn the_current_carries_the_float_in_every_world() {
    let mut s = experiment("09-agua.toml").build(&Catalog::builtin()).unwrap();
    let mut v = WorldView::default();
    let mut last = vec![0.0; s.info().worlds];
    for _ in 0..150 {
        s.advance(10).unwrap();
        for (world, speed) in last.iter_mut().enumerate() {
            s.view(world, &mut v);
            assert!(v.velocity[0] >= *speed - 1e-6 && v.velocity[0] <= 0.25 + 1e-6);
            *speed = v.velocity[0];
        }
    }
    assert!(last.iter().all(|v| *v > 0.20));
    assert_eq!(s.unstable_worlds(), 0);
}
