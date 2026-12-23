//! Compara el motor solo, la simulación sin capas y la simulación con viento.
//!
//! `cargo run --release -p sim-lab --example costo_capas`

use std::{path::Path, time::Instant};

use anyhow::Result;
use sim_core::{RigidBackend, Variation};
use sim_lab::{ControlConfig, Experiment, Wind, machine};
use sim_rigid::{Model, Mujoco};

const TICKS: u32 = 200;

fn main() -> Result<()> {
    machine::apply_local_settings(".".as_ref())?;
    let mut calm = Experiment::load(Path::new("experimentos/06-humanoide.toml"))?;
    calm.mundos = 256;
    calm.control = ControlConfig::Ninguno;
    let mut windy = calm.clone();
    windy.capas.viento = Some(Wind { velocidad: [3.0, 0.0, 0.0], ..Wind::default() });

    let mut raw = Mujoco::new(Model::from_file(&calm.modelo)?, calm.mundos, 0, None)?;
    let variation =
        Variation { position: calm.variacion.posicion, velocity: calm.variacion.velocidad };
    let (mut off, mut on) = (calm.build()?, windy.build()?);

    // Se alternan y se toma el mejor tiempo, para que la carga del equipo no los favorezca.
    let mut best = [f64::INFINITY; 3];
    for _ in 0..25 {
        raw.reset(calm.semilla, variation)?;
        off.reset()?;
        on.reset()?;
        let mut time = |i: usize, run: &mut dyn FnMut() -> Result<()>| -> Result<()> {
            let start = Instant::now();
            run()?;
            best[i] = best[i].min(start.elapsed().as_secs_f64());
            Ok(())
        };
        time(0, &mut || raw.step(TICKS))?;
        time(1, &mut || off.advance(TICKS))?;
        time(2, &mut || on.advance(TICKS))?;
    }
    for (name, seconds) in ["motor solo", "sin capas", "con viento"].iter().zip(best) {
        let rate = calm.mundos as f64 * TICKS as f64 / seconds;
        println!("{name:<11} {rate:>9.0} pasos/s  {:+.1} %", 100.0 * (seconds / best[0] - 1.0));
    }
    Ok(())
}
