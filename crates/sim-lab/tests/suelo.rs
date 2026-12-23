//! La capa de arena contra datos publicados y contra lo que se espera de un suelo.
//!
//! Los datos salen de Agarwal, Goldman y Kamrin, PNAS 120 (2023),
//! [arXiv 2205.14920](https://arxiv.org/abs/2205.14920). El artículo no trae tablas: se midieron
//! sobre sus figuras, que son vectoriales, o por el color en el mapa de la figura 7.

mod comun;

use std::{
    f32::consts::{FRAC_PI_4, PI},
    fs,
};

use comun::{experiment, folder};
use sim_core::{
    Body, BodyBatch, Geom, Layer, LayerContext, RigidInfo, Shape, Simulation, WorldView,
    WrenchBatch,
};
use sim_lab::{Catalog, Experiment};
use sim_soil::{Grains, Sand};

/// Fuerza y torque sobre una forma con el centro a `depth` metros, según su velocidad.
fn wrench(
    (shape, size, rotation): (Shape, [f32; 3], [f32; 4]),
    grains: Grains,
    depth: f32,
    linear: [f32; 3],
    angular: [f32; 3],
) -> [f32; 6] {
    // Con mucha masa el suelo no llega a frenarlo, y se ve la fuerza de la ley sin recortes.
    let bodies = vec![Body::default(), Body { mass: 1e9, movable: true, ..Body::default() }];
    let (color, offset) = ([1.0; 4], [0.0; 3]);
    let geoms = vec![Geom { shape, body: 1, size, color, offset, rotation, visible: true }];
    let info = RigidInfo { worlds: 1, dt: 0.001, bodies, geoms, ..RigidInfo::default() };
    let mut state = BodyBatch::new(1, 2);
    state.com[1] = [0.0, 0.0, -depth];
    (state.linear[1], state.angular[1]) = (linear, angular);
    let ctx = LayerContext { tick: 0, dt: info.dt, seed: 0, info: &info, bodies: &state };
    let mut out = WrenchBatch::new(1, 2);
    Sand::new(grains, 0.0, &info).step(&ctx, &mut out).unwrap();
    out.values[1]
}

const UPRIGHT: [f32; 4] = [1.0, 0.0, 0.0, 0.0];

/// Raíz de la media de los cuadrados.
fn rms(values: impl Iterator<Item = f32>) -> f32 {
    let (sum, n) = values.fold((0.0, 0.0), |(s, n), v| (s + v * v, n + 1.0));
    (sum / n as f32).sqrt()
}

/// Figura 4: fuerza según el ángulo de avance de tres cuerpos a 27 cm de profundidad, en kN.
/// La primera fila de cada eje es la simulación continua de referencia. La segunda, la ley
/// calculada por sus autores.
#[test]
fn matches_the_published_curves_by_angle() {
    const SPHERE: [[f32; 11]; 4] = [
        [-0.10, -0.20, -0.33, -0.51, -0.69, -0.88, -1.01, -1.07, -0.96, -0.73, -0.37],
        [-0.08, -0.16, -0.26, -0.38, -0.54, -0.69, -0.84, -0.90, -0.84, -0.63, -0.33],
        [-0.22, -0.21, -0.18, -0.10, 0.03, 0.25, 0.61, 1.04, 1.57, 2.12, 2.50],
        [-0.17, -0.15, -0.13, -0.07, 0.04, 0.27, 0.57, 1.01, 1.47, 1.88, 2.14],
    ];
    const ELLIPSOID: [[f32; 11]; 4] = [
        [-0.08, -0.16, -0.27, -0.42, -0.60, -0.79, -0.99, -1.03, -0.89, -0.63, -0.31],
        [-0.08, -0.13, -0.20, -0.28, -0.41, -0.61, -0.81, -0.91, -0.87, -0.67, -0.34],
        [-0.26, -0.25, -0.23, -0.17, -0.03, 0.23, 0.80, 1.47, 2.17, 2.78, 3.12],
        [-0.22, -0.21, -0.19, -0.15, -0.01, 0.30, 0.78, 1.44, 2.06, 2.60, 2.91],
    ];
    const CUBE: [[f32; 9]; 4] = [
        [-0.27, -0.40, -0.56, -0.71, -0.91, -1.07, -1.14, -1.07, -0.91],
        [-0.26, -0.36, -0.42, -0.53, -0.74, -0.90, -1.06, -1.05, -0.84],
        [-0.22, -0.19, -0.12, -0.02, 0.20, 0.70, 1.12, 1.61, 2.02],
        [-0.17, -0.18, -0.15, 0.03, 0.48, 0.77, 1.24, 1.62, 1.76],
    ];
    // El artículo da la profundidad inicial, y la fuerza se mide tras avanzar. No dice cuánto:
    // 3 cm explican a la vez las tres formas y todos los ángulos.
    const TRAVEL: f32 = 0.03;
    let diagonal = [(FRAC_PI_4 / 2.0).cos(), 0.0, 0.0, (FRAC_PI_4 / 2.0).sin()];
    let grains = Grains { strength: 0.92e6, friction: 0.4 };
    for (name, form, curves) in [
        ("esfera", (Shape::Sphere, [0.05, 0.0, 0.0], UPRIGHT), SPHERE.map(|c| c.to_vec())),
        (
            "elipsoide",
            (Shape::Ellipsoid, [0.075, 0.045, 0.045], UPRIGHT),
            ELLIPSOID.map(|c| c.to_vec()),
        ),
        ("cubo", (Shape::Box, [0.0375; 3], diagonal), CUBE.map(|c| c.to_vec())),
    ] {
        let n = curves[0].len();
        let forces: Vec<_> = (0..n)
            .map(|i| {
                let (sin, cos) = (15.0 * (i as f32 - (n / 2) as f32)).to_radians().sin_cos();
                let depth = 0.27 + TRAVEL * sin;
                wrench(form, grains, depth, [0.1 * cos, 0.0, -0.1 * sin], [0.0; 3])
            })
            .collect();
        // A 0° la base y la tapa del cubo se deslizan justo de canto, donde la ley da un salto.
        let kept: Vec<_> = (0..n).filter(|&i| name != "cubo" || i != n / 2).collect();
        let away = |x: &[f32], z: &[f32]| {
            rms(kept.iter().map(|&i| forces[i][0] / 1e3 - x[i]))
                .hypot(rms(kept.iter().map(|&i| forces[i][2] / 1e3 - z[i])))
        };
        let largest = curves[3].iter().copied().fold(0.0, f32::max);
        let gap = |a: usize, b: usize| rms(kept.iter().map(|&i| curves[a][i] - curves[b][i]));
        let (ours, authors) = (away(&curves[0], &curves[2]), gap(0, 1).hypot(gap(2, 3)));
        let theirs = away(&curves[1], &curves[3]);
        assert!(theirs < 0.02 * largest, "{name}: a {theirs} kN de la ley publicada");
        assert!(ours < 1.1 * authors, "{name}: {ours} contra {authors} kN de la referencia");
        assert!(forces.iter().all(|f| f[1].abs() < 0.01 * 1e3 * largest), "{name}: se desvía");
    }
}

/// Figura 5: un cilindro acostado que gira y se hunde, contra una simulación grano por grano.
/// Fuerza vertical en N y torque en N·m, de los 2 a los 10 cm de recorrido.
#[test]
fn matches_the_published_curves_by_depth() {
    const DRILL: [(f32, [f32; 9], [f32; 9]); 3] = [
        (
            1.0,
            [7.6, 12.9, 17.3, 21.1, 25.0, 29.5, 33.5, 36.5, 41.2],
            [0.07, 0.16, 0.27, 0.37, 0.45, 0.53, 0.66, 0.82, 0.97],
        ),
        (
            0.5,
            [7.9, 14.1, 19.7, 25.5, 29.9, 36.1, 41.3, 48.4, 53.0],
            [0.04, 0.08, 0.17, 0.25, 0.33, 0.40, 0.49, 0.59, 0.73],
        ),
        (
            0.25,
            [9.2, 15.9, 20.6, 27.6, 33.5, 39.4, 45.1, 51.4, 57.9],
            [0.02, 0.05, 0.10, 0.16, 0.20, 0.23, 0.30, 0.42, 0.46],
        ),
    ];
    let lying = [FRAC_PI_4.cos(), FRAC_PI_4.sin(), 0.0, 0.0];
    let form = (Shape::Cylinder, [0.025, 0.07, 0.0], lying);
    // La resistencia que da el artículo. La fricción con el cilindro era 0,4, pero entre
    // granos solo 0,21, y manda la menor.
    let grains = Grains { strength: 0.12e6, friction: 0.21 };
    for (turns, force, torque) in DRILL {
        let measured: Vec<_> = (2..=10)
            .map(|i| {
                // Empieza a contar cuando toca la superficie.
                let depth = 0.01 * i as f32 - 0.025;
                wrench(form, grains, depth, [0.0, 0.0, -0.1], [0.0, 0.0, -turns * PI])
            })
            .collect();
        let away = rms(measured.iter().zip(force).map(|(m, f)| m[2] - f));
        assert!(away < 0.12 * force[8], "a {turns}·π rad/s: {away} N");
        let away = rms(measured.iter().zip(torque).map(|(m, t)| m[5] - t));
        assert!(away < 0.12 * torque[8], "a {turns}·π rad/s: {away} N·m");
    }
}

/// Figura 7: lo que midieron Li, Zhang y Goldman (Science, 2013) en el laboratorio con una placa
/// en esferas de vidrio, en N/cm³. Filas: inclinación de 90° a −60°. Columnas: avance de −90°
/// (hacia arriba) a 90°. Se ajusta un solo número, la resistencia, como indica el método.
#[test]
fn matches_the_laboratory() {
    const DRAG: [[f32; 7]; 6] = [
        [-0.003, 0.040, 0.063, 0.094, 0.083, 0.079, 0.012],
        [-0.027, 0.020, 0.059, 0.106, 0.106, 0.098, 0.091],
        [-0.023, -0.023, -0.007, 0.087, 0.102, 0.087, 0.059],
        [-0.003, -0.007, 0.001, 0.028, 0.059, 0.040, 0.001],
        [0.016, 0.020, 0.032, 0.036, 0.020, -0.031, -0.085],
        [0.020, 0.036, 0.052, 0.067, 0.055, 0.036, -0.109],
    ];
    const LIFT: [[f32; 7]; 6] = [
        [-0.022, -0.022, -0.015, 0.001, 0.032, 0.040, 0.063],
        [-0.030, -0.015, 0.001, 0.048, 0.079, 0.110, 0.118],
        [-0.038, -0.030, -0.030, 0.071, 0.149, 0.173, 0.204],
        [-0.030, -0.038, -0.038, -0.015, 0.165, 0.204, 0.244],
        [-0.038, -0.038, -0.038, -0.038, 0.071, 0.165, 0.220],
        [-0.030, -0.030, -0.030, -0.022, -0.007, 0.032, 0.126],
    ];
    let grains = Grains { strength: 1.0, friction: 0.4 };
    let mut pairs = Vec::new();
    for row in 0..6 {
        for column in 0..7 {
            let (tilt, course) = (90 - 30 * row as i32, 30 * column as i32 - 90);
            // De canto exacto la fuerza salta, y no hay con qué comparar.
            if (tilt + course) % 180 == 0 {
                continue;
            }
            let half = (tilt as f32).to_radians() / 2.0;
            let (sin, cos) = (course as f32).to_radians().sin_cos();
            // Una placa tan fina que el borde no cuenta. La inclinación gira sobre y.
            let form = (Shape::Box, [0.0125, 0.0190, 1e-5], [half.cos(), 0.0, -half.sin(), 0.0]);
            let area = 4.0 * 0.0125 * 0.0190;
            let depth = 0.1;
            let force = wrench(form, grains, depth, [cos, 0.0, -sin], [0.0; 3]);
            pairs.push((-force[0] / (area * depth), DRAG[row][column]));
            pairs.push((force[2] / (area * depth), LIFT[row][column]));
        }
    }
    let sum = |f: fn(&(f32, f32)) -> f32| pairs.iter().map(f).sum::<f32>();
    let strength = sum(|(a, b)| a * b) / sum(|(a, _)| a * a);
    let away = rms(pairs.iter().map(|(a, b)| strength * a - b));
    assert_eq!(pairs.len(), 70);
    assert!(away < 0.017, "a {away} N/cm³ de lo medido, con una resistencia de {strength}");
    // Corresponde a una fricción interna razonable para esferas de vidrio.
    let looser = Grains::new(1450.0, 0.30, 0.4).strength / 1e6;
    let tighter = Grains::new(1450.0, 0.35, 0.4).strength / 1e6;
    assert!((looser..tighter).contains(&strength), "{looser} < {strength} < {tighter}");
}

/// Tabla S1: la resistencia según la fricción interna, con 3000 kg/m³. Con menos de 0,2 el
/// ajuste de los autores se aparta de su propia tabla.
#[test]
fn strength_follows_the_internal_friction() {
    for (internal, expected) in
        [(0.2, 0.28), (0.3, 0.51), (0.4, 0.92), (0.5, 1.58), (0.7, 5.32), (0.9, 12.32)]
    {
        let strength = Grains::new(3000.0, internal, 0.4).strength / 1e6;
        assert!((strength / expected - 1.0).abs() < 0.12, "{internal}: {strength} MN/m³");
    }
}

fn simulate(model: &str, settings: &str) -> Simulation {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("m.xml"), model).unwrap();
    let file = folder.path().join("e.toml");
    fs::write(&file, format!("nombre = \"x\"\nmodelo = \"m.xml\"\n{settings}")).unwrap();
    let catalog = Catalog::builtin();
    Experiment::load(&file, &catalog).unwrap().build(&catalog).unwrap()
}

fn view(simulation: &mut Simulation, world: usize) -> WorldView {
    let mut view = WorldView::default();
    simulation.view(world, &mut view);
    view
}

/// Una bola se hunde hasta que el suelo gastó toda la energía de la caída, y ahí se queda.
#[test]
fn a_falling_ball_stops_where_its_energy_runs_out() {
    let (radius, drop, density) = (0.05f32, 0.5f32, 7800.0f32);
    let mass = 4.0 / 3.0 * PI * radius.powi(3) * density;
    let form = (Shape::Sphere, [radius, 0.0, 0.0], UPRIGHT);
    let grains = Grains::new(1500.0, 0.6, 0.4);
    // Trabajo del suelo menos el del peso, sumado de a 0,1 mm desde que toca.
    let (mut depth, mut work) = (-radius, 0.0);
    while work < mass * 9.81 * (drop + depth) {
        work += 1e-4 * wrench(form, grains, depth + 5e-5, [0.0, 0.0, -1.0], [0.0; 3])[2];
        depth += 1e-4;
    }
    for dt in [0.001, 0.002, 0.004] {
        let model = format!(
            "<mujoco><option timestep=\"{dt}\"/><worldbody><body pos=\"0 0 {drop}\"><freejoint/>\
             <geom size=\"{radius}\" density=\"{density}\"/></body></worldbody></mujoco>"
        );
        let mut s = simulate(&model, "[capas.arena]\naltura = 0.0\n");
        s.advance((1.0 / dt) as u32).unwrap();
        let rest = view(&mut s, 0).com[2];
        assert!((rest as f32 + depth).abs() < 0.002, "con {dt} s: {rest} y no {}", -depth);
        // Ni se hunde de a poco ni tiembla.
        s.advance((20.0 / dt) as u32).unwrap();
        let later = view(&mut s, 0);
        assert!((later.com[2] - rest).abs() < 1e-5, "con {dt} s: de {rest} a {}", later.com[2]);
        assert!(later.kinetic_energy < 1e-9);
    }
}

/// Lo que se arrastra sube solo, con la pendiente en la que la figura 4 anula la fuerza
/// vertical: entre −15° y −30°. Nadie se lo indica al simulador.
#[test]
fn a_dragged_ball_climbs() {
    let model = "<mujoco><option timestep=\"0.0005\" integrator=\"implicitfast\"/><worldbody><body pos=\"0 0 -0.3\">\
        <joint name=\"x\" type=\"slide\" axis=\"1 0 0\"/><joint type=\"slide\" axis=\"0 0 1\"/>\
        <geom size=\"0.05\" mass=\"2\"/></body></worldbody>\
        <actuator><velocity joint=\"x\" kv=\"100000\"/></actuator></mujoco>";
    let mut s = simulate(
        model,
        "[control]\ntipo = \"senoidal\"\nfrecuencia = 0.0\namplitud = [0.0]\ncentro = [0.5]\n\
         [capas.arena]\naltura = 0.0\n",
    );
    let mut place = || {
        s.advance(400).unwrap();
        view(&mut s, 0).com
    };
    let (start, end) = (place(), place());
    let slope = (end[2] - start[2]).atan2(end[0] - start[0]).to_degrees();
    assert!((15.0..21.0).contains(&slope), "sube con {slope}°");
}

/// Cadenas de cuatro piezas que caen de cualquier manera: el suelo solo quita energía.
#[test]
fn never_gives_energy() {
    let model = "<mujoco><option timestep=\"0.002\"/><default><geom contype=\"0\" conaffinity=\"0\"/>\
        </default><worldbody><body pos=\"0 0 0.25\"><freejoint/><geom type=\"capsule\" size=\"0.03 0.1\"/>\
        <body pos=\"0 0 -0.13\"><joint type=\"ball\"/><geom type=\"box\" size=\"0.05 0.02 0.06\" pos=\"0 0 -0.06\"/>\
        <body pos=\"0 0 -0.12\"><joint axis=\"0 1 0\"/><geom type=\"ellipsoid\" size=\"0.03 0.05 0.06\" pos=\"0 0 -0.06\"/>\
        <body pos=\"0 0 -0.12\"><joint axis=\"1 0 0\"/><geom type=\"cylinder\" size=\"0.04 0.01\" pos=\"0 0 -0.02\"/>\
        </body></body></body></body></worldbody></mujoco>";
    let worlds = 32;
    let mut s = simulate(
        model,
        "mundos = 32\nvariacion = { posicion = 0.5, velocidad = 3.0 }\n[capas.arena]\naltura = 0.0\n",
    );
    s.advance(1).unwrap();
    let energy = |s: &mut Simulation, world| {
        let v = view(s, world);
        v.kinetic_energy + v.potential_energy
    };
    let start: Vec<_> = (0..worlds).map(|w| energy(&mut s, w)).collect();
    let mut lowest = start.clone();
    for _ in 0..1500 {
        s.advance(1).unwrap();
        for (world, lowest) in lowest.iter_mut().enumerate() {
            let now = energy(&mut s, world);
            let gained = now - *lowest;
            let spent = start[world] - *lowest;
            assert!(gained < 0.01 * spent.max(0.5), "el mundo {world} ganó {gained} J");
            *lowest = lowest.min(now);
        }
    }
    assert_eq!(s.unstable_worlds(), 0);
    assert!((0..worlds).all(|w| view(&mut s, w).kinetic_energy < 1e-6), "alguna no se detuvo");
}

/// Un pie de 100 g que sostiene 20 kg: la arena no lo hace rebotar.
#[test]
fn a_loaded_foot_does_not_bounce() {
    let model = "<mujoco><option timestep=\"0.002\" integrator=\"implicitfast\"/><worldbody>\
        <body pos=\"0 0 0.5\"><joint type=\"slide\" axis=\"0 0 1\"/><geom type=\"box\" size=\"0.1 0.1 0.1\" mass=\"20\"/>\
        <body pos=\"0 0 -0.3\"><joint name=\"pierna\" type=\"slide\" axis=\"0 0 1\"/><geom size=\"0.03\" mass=\"0.1\"/>\
        </body></body></worldbody>\
        <actuator><position joint=\"pierna\" kp=\"20000\" kv=\"200\"/></actuator></mujoco>";
    let mut s = simulate(model, "[capas.arena]\naltura = 0.0\n");
    let (mut lowest, mut bounce) = (f32::INFINITY, 0.0f32);
    for _ in 0..1500 {
        s.advance(1).unwrap();
        let foot = view(&mut s, 0).positions[1][2];
        lowest = lowest.min(foot);
        bounce = bounce.max(foot - lowest);
    }
    assert!(bounce < 0.005, "rebotó {bounce} m");
    assert!(view(&mut s, 0).kinetic_energy < 1e-4);
}

/// El cuadrúpedo se para sobre la arena, y se hunde más si es más blanda.
#[test]
fn the_quadruped_stands_on_sand() {
    let model = fs::read_to_string(folder().join("../modelos/cuadrupedo.xml")).unwrap();
    // El suelo rígido, un metro más abajo: solo lo sostiene la arena.
    let (floor, deeper) = ("type=\"plane\"", "type=\"plane\" pos=\"0 0 -1\"");
    assert_eq!(model.matches(floor).count(), 1);
    let model = model.replace(floor, deeper);
    let height = |internal: f64| {
        let mut s = simulate(
            &model,
            &format!(
                "pose = \"de-pie\"\n[control]\ntipo = \"senoidal\"\nfrecuencia = 0.0\n\
                 amplitud = [{zeros}]\ncentro = [{pose}]\n\
                 [capas.arena]\naltura = 0.0\nfriccion_interna = {internal}\n",
                zeros = ["0.0"; 12].join(", "),
                pose = ["0.0, 0.8, -1.45"; 4].join(", "),
            ),
        );
        s.advance(500).unwrap();
        let before = view(&mut s, 0);
        s.advance(1500).unwrap();
        let after = view(&mut s, 0);
        assert!((after.com[2] - before.com[2]).abs() < 1e-4, "se sigue hundiendo");
        assert!(after.kinetic_energy < 1e-6);
        after.com[2]
    };
    let (hard, soft) = (height(0.6), height(0.3));
    assert!(hard > 0.25, "se cayó: {hard}");
    assert!(soft < hard - 0.005, "la blanda lo sostiene igual: {soft} y {hard}");
}

/// Lo que promete la descripción del experimento incluido.
#[test]
fn the_included_sandbox() {
    let mut s = experiment("12-arena.toml").build(&Catalog::builtin()).unwrap();
    s.advance(2500).unwrap();
    let height = view(&mut s, 0).positions.iter().map(|p| p[2]).collect::<Vec<_>>();
    // Las dos primeras formas son la superficie y el fondo.
    let [stone, wood, steel, flat, _, upright, dragged] = height[2..] else {
        panic!("cambiaron las formas: {height:?}")
    };
    assert!(steel < stone - 0.03 && stone < wood - 0.03, "bolas a {steel}, {stone} y {wood}");
    // Miden 24 cm de lado y 4 de espesor: se compara lo que entró el borde más bajo.
    assert!(upright - 0.12 < 2.0 * (flat - 0.02), "de canto a {upright} y de plano a {flat}");
    assert!(dragged > 0.0, "la enterrada sigue a {dragged}");
}
