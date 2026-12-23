//! Prueba P1: rendimiento por lotes, fuerzas por mundo y reproducibilidad entre hilos.
//!
//! `cargo run --release -p sim-rigid --example p1_lotes -- modelo.xml [pose]`

use std::{path::Path, time::Instant};

use sim_core::{RigidBackend, Variation, WrenchBatch};
use sim_rigid::{Model, Mujoco};

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("falta el modelo");
    let pose = args.next();
    let path = Path::new(&path);
    let build = |worlds, threads| -> anyhow::Result<Mujoco> {
        let mut m = Mujoco::new(Model::from_file(path)?, worlds, threads, pose.as_deref())?;
        m.reset(1, &Variation { position: 0.02, velocity: 0.1, ..Default::default() })?;
        Ok(m)
    };

    println!("{} (MuJoCo {})", path.display(), sim_rigid::mujoco_version());
    println!("{:>7} {:>6} {:>14} {:>22}", "mundos", "hilos", "pasos/s", "con fuerzas por mundo");
    // Respeta el límite del proceso: con `taskset` se mide solo con los hilos permitidos.
    let all = std::thread::available_parallelism()?.get();
    for (worlds, threads) in [(1, 1), (64, all), (1024, 1), (1024, all), (4096, all)] {
        let mut plain = build(worlds, threads)?;
        let free = measure(worlds, |ticks| plain.step(ticks))?;

        let mut forced = build(worlds, threads)?;
        forced.track_bodies()?;
        let wrench = forces(worlds, forced.info().bodies.len());
        let coupled = measure(worlds, |ticks| {
            for _ in 0..ticks {
                forced.set_wrenches(&wrench);
                forced.step(1)?;
            }
            Ok(())
        })?;
        println!("{worlds:>7} {threads:>6} {free:>14.0} {coupled:>22.0}");
    }

    let run = |threads, chunk: u32| -> anyhow::Result<Vec<f64>> {
        let mut m = build(64, threads)?;
        m.set_wrenches(&forces(64, m.info().bodies.len()));
        for _ in 0..1000 / chunk {
            m.step(chunk)?;
        }
        Ok(m.save())
    };
    let reference = run(1, 1000)?;
    for (threads, chunk) in [(2, 1000), (all, 1000), (all, 1), (all / 2 + 1, 50)] {
        let same =
            run(threads, chunk)?.iter().zip(&reference).all(|(a, b)| a.to_bits() == b.to_bits());
        println!("idéntico bit a bit con {threads} hilos y de a {chunk} pasos: {same}");
    }
    let row = reference.len() / 64;
    println!("los mundos divergen entre sí: {}", reference[..row] != reference[row..2 * row]);
    Ok(())
}

/// Empuje lateral distinto en cada mundo sobre el primer cuerpo.
fn forces(worlds: usize, bodies: usize) -> WrenchBatch {
    let mut wrench = WrenchBatch::new(worlds, bodies);
    for world in 0..worlds {
        wrench.values[world * bodies + 1][0] = world as f32 * 0.01;
    }
    wrench
}

/// Pasos por segundo sumando todos los mundos, tras un calentamiento de 200 ticks.
fn measure(worlds: usize, mut step: impl FnMut(u32) -> anyhow::Result<()>) -> anyhow::Result<f64> {
    step(200)?;
    let (start, mut ticks) = (Instant::now(), 0u64);
    while start.elapsed().as_secs_f64() < 0.8 {
        step(10)?;
        ticks += 10;
    }
    Ok(ticks as f64 * worlds as f64 / start.elapsed().as_secs_f64())
}
