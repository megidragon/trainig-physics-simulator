//! Las mismas cuentas, escritas a mano con rayon.
//!
//! Son la vara de los kernels: tienen que dar lo mismo, y en la CPU los kernels tienen que rendir
//! al menos la mitad (decisión D5). También sirven donde CubeCL no tiene modo de CPU.
//!
//! Para repetir una cuenta muchas veces seguidas conviene hacerlo dentro de `rayon::scope`. Desde
//! fuera, los hilos se duermen al terminar cada una y hay que volver a despertarlos.

use anyhow::Result;
use glam::Vec4;
use rayon::prelude::*;

use crate::{
    Grid, Node, Particle,
    scatter::{Packed, blocks, sort},
};

/// Un paso de [`Heat`](crate::Heat): lee `now` y escribe `next`, menos las paredes.
pub fn heat(grid: Grid, now: &[f32], next: &mut [f32], rates: &[f32]) {
    let [nx, ny, nz] = grid.size;
    let worlds = next.par_chunks_mut(grid.world()).zip(now.par_chunks(grid.world())).zip(rates);
    worlds.for_each(|((next, now), rate)| {
        next.par_chunks_mut(nx * ny).enumerate().skip(1).take(nz - 2).for_each(|(z, next)| {
            for y in 1..ny - 1 {
                let row = |y: usize, z: usize| &now[(z * ny + y) * nx..][..nx];
                let (here, south, north) = (row(y, z), row(y - 1, z), row(y + 1, z));
                let (below, above) = (row(y, z - 1), row(y, z + 1));
                let next = &mut next[y * nx..][..nx];
                for x in 1..nx - 1 {
                    let around =
                        here[x - 1] + here[x + 1] + south[x] + north[x] + below[x] + above[x];
                    next[x] = here[x] + rate * (around - 6.0 * here[x]);
                }
            }
        });
    });
}

/// El reparto de [`Scatter`](crate::Scatter), con los mismos bloques de ocho colores.
pub struct Scatter {
    grid: Grid,
    particles: Vec<Packed>,
    starts: Vec<u32>,
}

impl Scatter {
    pub fn new(grid: Grid, particles: &[Particle]) -> Result<Self> {
        let (particles, starts) = sort(grid, particles)?;
        Ok(Self { grid, particles, starts })
    }

    /// Vacía `nodes` y reparte todas las partículas.
    pub fn run(&self, nodes: &mut [Node]) {
        assert_eq!(nodes.len(), self.grid.nodes());
        let [nx, ny, nz] = self.grid.size;
        let [bx, by, bz] = blocks(self.grid.size);
        nodes.par_chunks_mut(nx * ny).for_each(|nodes| nodes.fill(Node::default()));

        let nodes = Nodes(bytemuck::cast_slice_mut(nodes).as_mut_ptr());
        let [hx, hy, hz] = [bx, by, bz].map(|blocks| blocks.div_ceil(2));
        for color in 0..8 {
            (0..self.grid.worlds * hx * hy * hz).into_par_iter().for_each(|i| {
                let x = i % hx * 2 + color % 2;
                let y = i / hx % hy * 2 + color / 2 % 2;
                let z = i / (hx * hy) % hz * 2 + color / 4;
                if x < bx && y < by && z < bz {
                    let world = i / (hx * hy * hz);
                    let block = ((world * bz + z) * by + y) * bx + x;
                    let own = self.starts[block] as usize..self.starts[block + 1] as usize;
                    for particle in &self.particles[own] {
                        // SAFETY: `sort` comprobó que solo llega a nodos de su mundo: los de su
                        // bloque y los dos siguientes por eje. Entre dos bloques del mismo color
                        // hay cuatro.
                        unsafe { add(particle, &nodes, world * nx * ny * nz, nx, nx * ny) };
                    }
                }
            });
        }
    }
}

/// La rejilla, para escribirla desde varios hilos.
struct Nodes(*mut Vec4);

// SAFETY: solo la usa `add`, que exige que nadie más toque los mismos nodos.
unsafe impl Sync for Nodes {}

/// # Safety
///
/// Los nodos a los que llega la partícula tienen que existir, y nadie más puede estar usándolos.
/// `first` es el nodo cero de su mundo.
#[inline(always)]
unsafe fn add(particle: &Packed, nodes: &Nodes, first: usize, row: usize, plane: usize) {
    let &[position, carried, along_x, along_y, along_z] = particle;
    let base = (position - 0.5).floor();
    let offset = position - base;
    let (a, b, c) = (1.5 - offset, offset - 1.0, offset - 0.5);
    let w = [0.5 * a * a, 0.75 - b * b, 0.5 * c * c];
    let corner = first + base.z as usize * plane + base.y as usize * row + base.x as usize;
    for k in 0..3 {
        for j in 0..3 {
            let here = carried + along_y * (j as f32 - offset.y) + along_z * (k as f32 - offset.z);
            let weight = w[j].y * w[k].z;
            for (i, w) in w.iter().enumerate() {
                let what = (here + along_x * (i as f32 - offset.x)) * (weight * w.x);
                // SAFETY: lo asegura quien llama.
                unsafe { *nodes.0.add(corner + k * plane + j * row + i) += what };
            }
        }
    }
}
