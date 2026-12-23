//! Las capas tratan a cada mundo según lo que pesa en él.

use std::fs;

use sim_env::Environment;
use sim_lab::{Catalog, Experiment};

const STEPS: usize = 300;

/// Cuerpos sueltos livianos, que son a los que más les pesa lo que hace una capa.
fn model(mass: f64) -> String {
    let [ball, plank, egg, arm] = [2.0, 0.6, 0.3, 0.2].map(|m| m * mass);
    format!(
        r#"<mujoco><option timestep="0.002"/><worldbody>
<geom type="plane" pos="0 0 -1" size="0 0 .1"/>
<body name="bola" pos="0 0 .2"><freejoint/><geom size=".05" mass="{ball}"/></body>
<body name="tabla" pos="1 0 .2" euler="20 30 0"><freejoint/><geom type="box" size=".1 .05 .02" mass="{plank}"/></body>
<body name="huevo" pos="2 0 .2" euler="50 0 0"><freejoint/><geom type="ellipsoid" size=".04 .05 .08" mass="{egg}"/>
  <body name="brazo" pos=".04 0 0"><joint axis="0 1 0"/><geom type="capsule" fromto="0 0 0 .2 0 0" size=".02" mass="{arm}"/></body></body>
</worldbody></mujoco>"#
    )
}

/// Cómo se mueve cada mundo, bit a bit. En lo que ya está quieto quedan velocidades de 1e-40,
/// donde los números pierden cifras: cuentan como cero.
fn run(model: &str, layer: &str, mass: Vec<f64>) -> Vec<Vec<u32>> {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("m.xml"), model).unwrap();
    let file = folder.path().join("e.toml");
    let worlds = mass.len();
    let text = format!("nombre = \"x\"\nmodelo = \"m.xml\"\nmundos = {worlds}\n{layer}");
    fs::write(&file, text).unwrap();
    let catalog = Catalog::builtin();
    let e = Experiment::load(&file, &catalog).unwrap();
    let names: Vec<_> = ["bola", "tabla", "huevo", "brazo"]
        .iter()
        .flat_map(|body| {
            ["posicion", "velocidad", "giro"].map(|what| format!("cuerpo/{body}/{what}"))
        })
        .collect();
    let mut env = Environment::new(e, &catalog, &names, 1, u64::MAX, Some(mass), None).unwrap();
    let mut out = vec![Vec::new(); worlds];
    for _ in 0..STEPS {
        let rows = env.advance(&[]).unwrap();
        env.finish(vec![0.0; worlds], vec![false; worlds]).unwrap();
        for (out, row) in out.iter_mut().zip(rows.chunks_exact(rows.len() / worlds)) {
            out.extend(row.iter().map(|v| if v.abs() < 1e-30 { 0 } else { v.to_bits() }));
        }
    }
    out
}

/// Un mundo con otra masa se mueve como un modelo con esa masa. Con potencias de dos no hay
/// redondeo, y coincide todo.
#[test]
fn layers_know_what_each_world_weighs() {
    let factors = vec![1.0, 2.0, 0.25, 0.03125];
    for layer in [
        "[capas.arena]\naltura = 0.0\n",
        "[capas.agua]\nnivel = 0.0\n",
        "[capas.viento]\nvelocidad = [20.0, 0.0, 0.0]\ndensidad = 500.0\n",
    ] {
        let varied = run(&model(1.0), layer, factors.clone());
        for (factor, world) in factors.iter().zip(&varied) {
            let own = run(&model(*factor), layer, vec![1.0]);
            assert!(own[0] == *world, "masa × {factor}, con {layer}");
        }
        assert!(varied[0] != varied[1], "la masa no cambia nada con {layer}");
    }
}
