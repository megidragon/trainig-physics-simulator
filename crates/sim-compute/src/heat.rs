//! Difusión de calor en tres dimensiones.

use anyhow::{Result, ensure};
use cubecl::{calculate_cube_count_elemwise, prelude::*};

use crate::{Compute, Grid, Target, target::Buffer};

/// Temperatura de todos los mundos. Las paredes de cada uno la conservan fija.
///
/// Cada paso es la diferencia finita explícita de siete puntos. El dato de cada mundo es
/// `α·dt/h²`, sin unidades. Por encima de 1/6 la cuenta oscila sin parar, así que se rechaza.
pub struct Heat {
    compute: Compute,
    grid: Grid,
    now: Buffer<f32>,
    next: Buffer<f32>,
    rates: Buffer<f32>,
}

impl Heat {
    /// `temperatures` en el orden de [`Grid`], y un valor de `rates` por mundo.
    pub fn new(compute: &Compute, grid: Grid, temperatures: &[f32], rates: &[f32]) -> Result<Self> {
        grid.check()?;
        ensure!(
            temperatures.len() == grid.nodes(),
            "llegaron {} temperaturas para {} nodos",
            temperatures.len(),
            grid.nodes()
        );
        ensure!(
            rates.len() == grid.worlds,
            "llegaron {} velocidades de difusión para {} mundos",
            rates.len(),
            grid.worlds
        );
        if let Some(world) = rates.iter().position(|rate| !(0.0..=1.0 / 6.0).contains(rate)) {
            anyhow::bail!(
                "en el mundo {world}, α·dt/h² vale {} y tiene que estar entre 0 y 1/6: usa un \
                 paso más corto o celdas más grandes",
                rates[world]
            );
        }
        Ok(Self {
            now: Buffer::new(compute, temperatures)?,
            next: Buffer::new(compute, temperatures)?,
            rates: Buffer::new(compute, rates)?,
            compute: compute.clone(),
            grid,
        })
    }

    /// Pide `steps` pasos. No espera a que terminen.
    pub fn step(&mut self, steps: u32) -> Result<()> {
        let [nx, ny, nz] = self.grid.size;
        let client = &self.compute.client;
        if let Target::Cpu(threads) = self.compute.target() {
            // SAFETY: `new` comprobó los largos, y las filas interiores tienen todos sus vecinos
            // dentro del mismo mundo. Entre dos barreras, cada fila la escribe un solo hilo.
            unsafe {
                on_cores::launch_unchecked(
                    client,
                    CubeCount::new_single(),
                    CubeDim::new_1d(threads as u32),
                    self.now.arg(),
                    self.next.arg(),
                    self.rates.arg(),
                    nx,
                    ny,
                    nz,
                    steps,
                );
            }
            if steps % 2 == 1 {
                std::mem::swap(&mut self.now, &mut self.next);
            }
            return Ok(());
        }
        let dim = CubeDim::new_1d(256);
        let inside = self.grid.worlds * (nx - 2) * (ny - 2) * (nz - 2);
        let count = calculate_cube_count_elemwise(client, inside, dim);
        for _ in 0..steps {
            // SAFETY: como arriba, y cada celda la escribe un solo hilo.
            unsafe {
                on_gpu::launch_unchecked(
                    client,
                    count.clone(),
                    dim,
                    self.now.arg(),
                    self.next.arg(),
                    self.rates.arg(),
                    nx,
                    ny,
                    nz,
                );
            }
            std::mem::swap(&mut self.now, &mut self.next);
        }
        Ok(())
    }

    /// Las temperaturas después del último paso pedido.
    pub fn read(&self) -> Result<Vec<f32>> {
        self.now.read(&self.compute)
    }
}

/// Un paso en la celda `at`.
#[cube]
fn cell(now: &mut [f32], next: &mut [f32], at: usize, row: usize, plane: usize, rate: f32) {
    let here = now[at];
    let around = now[at - 1]
        + now[at + 1]
        + now[at - row]
        + now[at + row]
        + now[at - plane]
        + now[at + plane];
    next[at] = here + rate * (around - 6.0 * here);
}

/// En la CPU, cada hilo recorre un grupo de filas seguidas. Los pasos van en un solo
/// lanzamiento, porque lanzar cuesta más que un paso en una rejilla chica.
#[cube(launch_unchecked)]
fn on_cores(
    a: &mut [f32],
    b: &mut [f32],
    rates: &[f32],
    nx: usize,
    ny: usize,
    nz: usize,
    steps: u32,
) {
    for step in 0..steps {
        if step % 2 == 0 {
            rows(a, b, rates, nx, ny, nz);
        } else {
            rows(b, a, rates, nx, ny, nz);
        }
        sync_cube();
    }
}

#[cube]
fn rows(now: &mut [f32], next: &mut [f32], rates: &[f32], nx: usize, ny: usize, nz: usize) {
    let per_world = (ny - 2) * (nz - 2);
    let rows = rates.len() * per_world;
    let threads = CUBE_DIM as usize;
    let share = rows.div_ceil(threads);
    let first = UNIT_POS as usize * share;
    for row in first..clamp_max(first + share, rows) {
        let world = row / per_world;
        let y = row % per_world % (ny - 2) + 1;
        let z = row % per_world / (ny - 2) + 1;
        let start = ((world * nz + z) * ny + y) * nx;
        for x in 1..nx - 1 {
            cell(now, next, start + x, nx, nx * ny, rates[world]);
        }
    }
}

/// En la GPU hay un hilo por celda y un lanzamiento por paso.
#[cube(launch_unchecked)]
fn on_gpu(now: &mut [f32], next: &mut [f32], rates: &[f32], nx: usize, ny: usize, nz: usize) {
    let row = ABSOLUTE_POS / (nx - 2);
    let plane = row / (ny - 2);
    let world = plane / (nz - 2);
    if world < rates.len() {
        let x = ABSOLUTE_POS % (nx - 2) + 1;
        let y = row % (ny - 2) + 1;
        let z = plane % (nz - 2) + 1;
        cell(now, next, ((world * nz + z) * ny + y) * nx + x, nx, nx * ny, rates[world]);
    }
}
