//! Cuentas pesadas escritas una sola vez, para el procesador o para la GPU.
//!
//! Los kernels se escriben con [CubeCL](https://github.com/tracel-ai/cubecl), que los traduce
//! al ejecutarlos: con LLVM para la CPU y para CUDA, y a SPIR-V para Vulkan. Ningún tipo suyo
//! sale de este módulo. Cada cuenta se crea sobre un [`Compute`] y guarda allí sus datos:
//!
//! ```no_run
//! use sim_compute::{Compute, Grid, Heat, Target};
//!
//! # fn main() -> anyhow::Result<()> {
//! let compute = Compute::open(Target::Vulkan)?;
//! let grid = Grid { worlds: 64, size: [32, 32, 32] };
//! let mut heat = Heat::new(&compute, grid, &vec![20.0; grid.nodes()], &[0.1; 64])?;
//! heat.step(100)?;
//! let temperatures = heat.read()?;
//! # Ok(())
//! # }
//! ```
//!
//! La física se escribe una vez, y cambia cómo se reparte el trabajo. En la CPU conviene un
//! hilo por núcleo, con un trozo grande cada uno, y pocos lanzamientos. En la GPU, un hilo por
//! celda o por partícula.

pub mod by_hand;
mod heat;
mod scatter;
mod target;

pub use heat::Heat;
pub use scatter::{Limits, Node, Particle, Scatter};
pub use target::{Compute, Target};

/// Rejilla regular, igual en todos los mundos.
///
/// Los nodos se guardan mundo por mundo. Dentro de cada uno, `x` avanza más rápido que `y`, e
/// `y` más rápido que `z`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub worlds: usize,
    /// Nodos en `x`, `y`, `z`.
    pub size: [usize; 3],
}

impl Grid {
    /// Nodos de un mundo.
    pub fn world(&self) -> usize {
        self.size.iter().product()
    }

    /// Nodos de todos los mundos.
    pub fn nodes(&self) -> usize {
        self.worlds * self.world()
    }

    /// Las dos cuentas miran a los vecinos: hacen falta tres nodos por eje. Los índices de los
    /// kernels son de 32 bits.
    fn check(&self) -> anyhow::Result<()> {
        let [nx, ny, nz] = self.size;
        anyhow::ensure!(self.worlds > 0, "hace falta al menos un mundo");
        anyhow::ensure!(
            nx.min(ny).min(nz) >= 3,
            "la rejilla necesita al menos 3 nodos por eje y tiene {nx} × {ny} × {nz}"
        );
        anyhow::ensure!(
            self.nodes() <= i32::MAX as usize / 4,
            "la rejilla tiene {} nodos y el máximo es {}: usa menos mundos o celdas más grandes",
            self.nodes(),
            i32::MAX / 4
        );
        Ok(())
    }
}
