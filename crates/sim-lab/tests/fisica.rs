//! Comparación con soluciones analíticas.

mod comun;

use comun::experiment;
use sim_core::{Simulation, WorldView};
use sim_lab::Catalog;

const G: f64 = 9.81;

fn view(simulation: &mut Simulation) -> WorldView {
    let mut view = WorldView::default();
    simulation.view(0, &mut view);
    view
}

#[test]
fn free_fall() {
    let mut s = experiment("01-caida.toml").build(&Catalog::builtin()).unwrap();
    let start = view(&mut s).com[2];
    let ticks = 200;
    s.advance(ticks).unwrap();
    let (t, v) = (s.time(), view(&mut s));
    let exact = start - 0.5 * G * t * t;
    // El integrador de primer orden se adelanta g·t·dt/2.
    let expected = exact - 0.5 * G * t * s.info().dt;
    assert!((v.com[2] - expected).abs() < 1e-9, "{} contra {expected}", v.com[2]);
    assert!((v.com[2] - exact).abs() < 0.005);
    assert!((v.velocity[2] + G * t).abs() < 1e-9);
}

/// Aceleración en la rampa: g·(sen θ − μ·cos θ), o cero si la fricción alcanza.
#[test]
fn inclined_plane() {
    let mut s = experiment("02-plano-inclinado.toml").build(&Catalog::builtin()).unwrap();
    let blocks: Vec<usize> = (0..s.info().geoms.len())
        .filter(|&g| s.info().bodies[s.info().geoms[g].body].movable)
        .collect();
    let slope = 25f64.to_radians();
    let step = (0.2 / s.info().dt).round() as u32;
    let mut along = Vec::new();
    for _ in 0..3 {
        s.advance(step).unwrap();
        let positions = view(&mut s).positions;
        along.push(
            blocks
                .iter()
                .map(|&g| {
                    positions[g][0] as f64 * slope.cos() - positions[g][2] as f64 * slope.sin()
                })
                .collect::<Vec<_>>(),
        );
    }
    for (i, (name, friction)) in
        [("hielo", 0.05), ("madera", 0.3), ("goma", 0.9)].iter().enumerate()
    {
        let measured = (along[2][i] - 2.0 * along[1][i] + along[0][i]) / (0.2 * 0.2);
        let expected = (G * (slope.sin() - friction * slope.cos())).max(0.0);
        assert!((measured - expected).abs() < 0.03, "{name}: {measured} contra {expected}");
    }
    assert!((along[2][2] - along[0][2]).abs() < 0.002, "la goma se deslizó");
}

#[test]
fn pendulum_conserves_energy() {
    let mut s = experiment("03-pendulo.toml").build(&Catalog::builtin()).unwrap();
    let energy = |s: &mut Simulation| {
        let v = view(s);
        v.kinetic_energy + v.potential_energy
    };
    let start = energy(&mut s);
    let mut fastest = 0.0f64;
    for _ in 0..100 {
        s.advance(100).unwrap();
        fastest = fastest.max(view(&mut s).kinetic_energy);
        assert!((energy(&mut s) - start).abs() < 1e-3 * fastest.max(1.0), "a los {} s", s.time());
    }
    assert!(fastest > 5.0, "el péndulo casi no se movió");
}

/// En aire quieto: v(t) = vₜ·tanh(g·t/vₜ), con vₜ = √(2·m·g / (ρ·Cd·A)).
#[test]
fn drag_reaches_terminal_velocity() {
    let mut e = experiment("04-viento.toml");
    let wind = &mut e.capas.get_mut("viento").unwrap().valores;
    wind.set("velocidad", [0.0; 3]);
    let resistance =
        wind.number("densidad") * wind.number("arrastre") * std::f64::consts::PI * 0.2 * 0.2;
    let mut s = e.build(&Catalog::builtin()).unwrap();
    let terminal = (2.0 * 0.08 * G / resistance).sqrt();
    for _ in 0..4 {
        s.advance(100).unwrap();
        let expected = terminal * (G * s.time() / terminal).tanh();
        let measured = -view(&mut s).velocity[2];
        assert!((measured - expected).abs() < 0.01 * expected, "{measured} contra {expected}");
    }
}

/// Un cuerpo muy liviano en viento fuerte no debe oscilar ni superar al viento.
#[test]
fn drag_never_overshoots() {
    let mut e = experiment("04-viento.toml");
    let wind = &mut e.capas.get_mut("viento").unwrap().valores;
    wind.set("velocidad", [40.0, 0.0, 0.0]);
    wind.set("densidad", 5000.0);
    let mut s = e.build(&Catalog::builtin()).unwrap();
    let mut last = 0.0;
    for _ in 0..100 {
        s.advance(1).unwrap();
        let speed = view(&mut s).velocity[0];
        assert!(speed >= last - 1e-4 && speed <= 40.0 + 1e-3, "{last} → {speed}");
        last = speed;
    }
    assert!(last > 39.0);
}

#[test]
fn quadruped_keeps_standing() {
    let mut s = experiment("05-cuadrupedo.toml").build(&Catalog::builtin()).unwrap();
    s.advance((10.0 / s.info().dt) as u32).unwrap();
    let mut v = WorldView::default();
    for world in 0..s.info().worlds {
        s.view(world, &mut v);
        assert!(v.com[2] > 0.25, "el mundo {world} se cayó");
    }
    assert_eq!(s.unstable_worlds(), 0);
}
