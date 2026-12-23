//! Prueba P2: cuánto rinde cada kernel en cada destino, y la misma cuenta escrita a mano.
//!
//! `cargo run --release -p sim-compute --example p2_kernels -- [hilos]`

use std::{env, thread, time::Instant};

use anyhow::Result;
use glam::{Mat3, Vec3};
use sim_compute::{Compute, Grid, Heat, Limits, Node, Particle, Scatter, Target, by_hand};
use sim_core::rng;

/// Partículas por celda, lo habitual en MPM.
const PER_CELL: usize = 8;

fn main() -> Result<()> {
    // Dos hilos quedan libres para los que lanzan las cuentas. Con `taskset` se cuentan solo los
    // permitidos.
    let threads = match env::args().nth(1) {
        Some(threads) => threads.parse()?,
        None => thread::available_parallelism()?.get().saturating_sub(2).max(1),
    };
    rayon::ThreadPoolBuilder::new().num_threads(threads).build_global()?;
    let mut targets = vec![];
    for target in [Target::Cpu(threads), Target::Vulkan, Target::Cuda] {
        match Compute::open(target) {
            Ok(compute) => targets.push(compute),
            Err(error) => println!("{error:#}"),
        }
    }

    println!("\nDifusión de calor, en millones de celdas por segundo\n{HEADER}");
    for (worlds, side) in [(1, 32), (64, 32), (1, 64), (1, 128), (1, 256)] {
        heat(Grid { worlds, size: [side; 3] }, threads, &targets)?;
    }
    println!("\nReparto a la rejilla, en millones de partículas por segundo\n{HEADER}");
    for (worlds, side) in [(1, 32), (16, 32), (1, 64), (1, 96)] {
        let grid = Grid { worlds, size: [side; 3] };
        if let Err(error) = scatter(grid, threads, &targets) {
            println!("{error:#}");
        }
    }
    Ok(())
}

fn heat(grid: Grid, threads: usize, targets: &[Compute]) -> Result<()> {
    let first: Vec<f32> = (0..grid.nodes()).map(|i| random(&[i as u64])).collect();
    let rates = vec![0.1; grid.worlds];
    let cells = grid.worlds * grid.size.map(|nodes| nodes - 2).iter().product::<usize>();

    let (mut now, mut next) = (first.clone(), first.clone());
    let mut by_hand = |now: &mut Vec<f32>, steps| -> Result<()> {
        rayon::scope(|_| {
            for _ in 0..steps {
                by_hand::heat(grid, now, &mut next, &rates);
                std::mem::swap(now, &mut next);
            }
        });
        Ok(())
    };
    // Se comparan después de los mismos pasos, que se dan antes de medir.
    by_hand(&mut now, 20)?;
    let expected = now.clone();
    let hand = Speed::measure(cells, |steps| by_hand(&mut now, steps))?;
    hand.print(grid, &format!("a mano, {threads} hilos"), None);
    for compute in targets {
        let mut heat = Heat::new(compute, grid, &first, &rates)?;
        heat.step(20)?;
        let found = heat.read()?;
        let worst = found.iter().zip(&expected).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        let speed = Speed::measure(cells, |steps| {
            heat.step(steps)?;
            compute.wait()
        })?;
        speed.print(grid, &compute.target().to_string(), Some((&hand, worst)));
    }
    Ok(())
}

fn scatter(grid: Grid, threads: usize, targets: &[Compute]) -> Result<()> {
    let room = Vec3::from(grid.size.map(|nodes| nodes as f32 - 2.001));
    let per_world = grid.size.map(|nodes| nodes - 2).iter().product::<usize>() * PER_CELL;
    let vector = |key: u64, i: u64| Vec3::from([0, 1, 2].map(|axis| random(&[key, i, axis])));
    let signed = |key, i| vector(key, i) - 0.5;
    let particles: Vec<Particle> = (0..(grid.worlds * per_world) as u64)
        .map(|i| Particle {
            position: 0.5 + vector(0, i) * room,
            mass: 1.0,
            momentum: signed(1, i),
            affine: Mat3::from_cols(signed(2, i), signed(3, i), signed(4, i)),
        })
        .collect();

    let mut expected = vec![Node::default(); grid.nodes()];
    let by_hand = by_hand::Scatter::new(grid, &particles)?;
    let hand = Speed::measure(particles.len(), |times| {
        rayon::scope(|_| (0..times).for_each(|_| by_hand.run(&mut expected)));
        Ok(())
    })?;
    hand.print(grid, &format!("a mano, {threads} hilos"), None);
    let limits = Limits { mass: 8.0 * PER_CELL as f32, momentum: 8.0 * PER_CELL as f32 };
    for compute in targets {
        let mut scatter = Scatter::new(compute, grid, &particles, limits)?;
        let speed = Speed::measure(particles.len(), |times| {
            (0..times).for_each(|_| scatter.run());
            compute.wait()
        })?;
        let each = |(a, b): (&Node, &Node)| {
            (a.mass - b.mass).abs().max((a.momentum - b.momentum).abs().max_element())
        };
        let worst = scatter.read()?.iter().zip(&expected).map(each).fold(0.0, f32::max);
        speed.print(grid, &compute.target().to_string(), Some((&hand, worst)));
    }
    Ok(())
}

const HEADER: &str = "    rejilla                          seguidos        de a uno     diferencia";

/// Millones de elementos por segundo.
struct Speed {
    /// Con muchas repeticiones pedidas de una vez.
    together: f64,
    /// Esperando a que termine cada una, como cuando otra parte del simulador necesita el
    /// resultado en el mismo tick.
    apart: f64,
}

impl Speed {
    fn measure(elements: usize, mut work: impl FnMut(u32) -> Result<()>) -> Result<Self> {
        let together = best(elements, &mut work)?;
        let apart = best(elements, |times| (0..times).try_for_each(|_| work(1)))?;
        Ok(Self { together, apart })
    }

    fn print(&self, grid: Grid, name: &str, reference: Option<(&Self, f32)>) {
        let place = format!("{:>3} × {}³", grid.worlds, grid.size[0]);
        let Self { together, apart } = self;
        match reference {
            None => println!("{place:<11} {name:<18} {together:7.0}         {apart:7.0}"),
            Some((hand, worst)) => println!(
                "{:<11} {name:<18} {together:7.0} {:5.1}×  {apart:7.0} {:5.1}×  {worst:.0e}",
                "",
                together / hand.together,
                apart / hand.apart
            ),
        }
    }
}

/// La mejor de cinco tandas, para que pese menos lo que hagan otros programas.
fn best(elements: usize, mut work: impl FnMut(u32) -> Result<()>) -> Result<f64> {
    let (mut times, mut round, mut best) = (1, 0, 0.0f64);
    while round < 5 {
        let clock = Instant::now();
        work(times)?;
        let seconds = clock.elapsed().as_secs_f64();
        if seconds < 0.05 {
            times *= if seconds < 0.005 { 8 } else { 2 };
            continue;
        }
        best = best.max(f64::from(times) * elements as f64 / seconds / 1e6);
        round += 1;
    }
    Ok(best)
}

/// Uniforme en `[0, 1)`.
fn random(key: &[u64]) -> f32 {
    (rng::hash(7, key) >> 40) as f32 / (1u64 << 24) as f32
}
