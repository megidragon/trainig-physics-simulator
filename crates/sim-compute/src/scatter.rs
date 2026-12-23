//! Reparto de la masa y la cantidad de movimiento de las partículas a una rejilla, como en
//! MLS-MPM: cada una llega a los 27 nodos más cercanos, con pesos cuadráticos.
//!
//! Dos partículas vecinas suman en los mismos nodos, así que no se pueden repartir a la vez sin
//! más. Para evitarlo se ordenan por bloques de [`SIDE`] nodos de lado, y luego:
//!
//! - **En la CPU** los bloques se dividen en ocho colores. Los de un mismo color no comparten
//!   nodos, y cada hilo suma los suyos directamente.
//! - **En la GPU** cada bloque se suma aparte, en la memoria propia de un grupo de hilos, y
//!   después pasa a la rejilla. Suma con enteros: no todas las GPU tienen sumas atómicas en coma
//!   flotante, y con enteros el resultado no depende del orden.

use anyhow::{Context, Result, ensure};
use bytemuck::{Pod, Zeroable};
use cubecl::{calculate_cube_count_elemwise, prelude::*};
use glam::{Mat3, Vec3, Vec4};

use crate::{Compute, Grid, Target, target::Buffer};

/// Nodos por lado de un bloque.
const SIDE: usize = 4;
/// Nodos por lado a los que llegan las partículas de un bloque.
const NEAR: usize = SIDE + 2;
/// Vectores que ocupa cada partícula.
const FIELDS: usize = 5;
/// En cuántas unidades enteras se divide el límite de un nodo. Deja libre la mitad de lo que
/// entra en un entero de 32 bits, para poder notar que se pasó.
const UNITS: f32 = (1 << 30) as f32;

/// Una partícula lista para repartir. Las longitudes se miden en celdas, desde el nodo cero de
/// su mundo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub position: Vec3,
    /// En kg.
    pub mass: f32,
    /// En kg·m/s.
    pub momentum: Vec3,
    /// Cuánto cambia `momentum` por cada celda que un nodo se aleja de la partícula. En MLS-MPM
    /// reúne el giro y la deformación de la partícula y el empuje de su tensión.
    pub affine: Mat3,
}

/// Lo que juntó un nodo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
#[repr(C, align(16))]
pub struct Node {
    pub mass: f32,
    pub momentum: Vec3,
}

/// Lo más que puede juntar un nodo, en kg y en kg·m/s por eje. La GPU redondea cada suma a una
/// milmillonésima parte de estos valores, así que conviene no exagerarlos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub mass: f32,
    pub momentum: f32,
}

/// Las partículas de todos los mundos y la rejilla en la que se reparten.
pub struct Scatter {
    compute: Compute,
    grid: Grid,
    limits: Limits,
    particles: Buffer<Vec4>,
    /// Primera partícula de cada bloque, y al final la cantidad total.
    starts: Buffer<u32>,
    nodes: Buffer<[i32; 4]>,
}

impl Scatter {
    /// `particles` trae las de un mundo detrás de las de otro, la misma cantidad en todos.
    pub fn new(
        compute: &Compute,
        grid: Grid,
        particles: &[Particle],
        limits: Limits,
    ) -> Result<Self> {
        ensure!(
            limits.mass > 0.0 && limits.momentum > 0.0,
            "los límites de un nodo tienen que ser mayores que cero"
        );
        let (sorted, starts) = sort(grid, particles)?;
        for (i, particle) in particles.iter().enumerate() {
            within(particle, limits).with_context(|| name(i, particles.len() / grid.worlds))?;
        }
        Ok(Self {
            particles: Buffer::new(compute, sorted.as_flattened())?,
            starts: Buffer::new(compute, &starts)?,
            nodes: Buffer::new(compute, &vec![[0; 4]; grid.nodes()])?,
            compute: compute.clone(),
            grid,
            limits,
        })
    }

    /// Vacía la rejilla y reparte todas las partículas. No espera a que termine.
    pub fn run(&mut self) {
        let [nx, ny, nz] = self.grid.size;
        let [bx, by, bz] = blocks(self.grid.size);
        let client = &self.compute.client;
        if let Target::Cpu(threads) = self.compute.target() {
            // SAFETY: `new` comprobó que cada partícula llega solo a nodos de su mundo, y ordenó
            // por bloque. Entre dos barreras, los bloques en curso no comparten nodos.
            unsafe {
                on_cores::launch_unchecked(
                    client,
                    CubeCount::new_single(),
                    CubeDim::new_1d(threads as u32),
                    self.particles.arg(),
                    self.starts.arg(),
                    self.nodes.arg(),
                    nx,
                    ny,
                    nz,
                    bx,
                    by,
                    bz,
                );
            }
            return;
        }
        let dim = CubeDim::new_1d(128);
        let count = |units| calculate_cube_count_elemwise(client, units, dim);
        // SAFETY: como arriba, y las sumas que se cruzan son atómicas.
        unsafe {
            clear::launch_unchecked(client, count(self.grid.nodes()), dim, self.nodes.arg());
            on_groups::launch_unchecked(
                client,
                count(self.grid.worlds * bx * by * bz * dim.num_elems() as usize),
                dim,
                self.particles.arg(),
                self.starts.arg(),
                self.nodes.arg_as::<i32>(),
                nx,
                ny,
                nz,
                bx,
                by,
                bz,
                UNITS / self.limits.mass,
                UNITS / self.limits.momentum,
            );
        }
    }

    /// Lo que juntó cada nodo en el último reparto, en el orden de [`Grid`].
    ///
    /// Da un error si alguno pasó de los límites. Con enteros, uno que los triplica puede pasar
    /// inadvertido.
    pub fn read(&self) -> Result<Vec<Node>> {
        let raw = self.nodes.read(&self.compute)?;
        let nodes: Vec<Node> = if let Target::Cpu(_) = self.compute.target() {
            bytemuck::pod_collect_to_vec(&raw)
        } else {
            let (mass, momentum) = (self.limits.mass / UNITS, self.limits.momentum / UNITS);
            raw.iter()
                .map(|&[m, x, y, z]| Node {
                    mass: m as f32 * mass,
                    momentum: Vec3::new(x as f32, y as f32, z as f32) * momentum,
                })
                .collect()
        };
        let within = |node: &Node| {
            (0.0..=self.limits.mass).contains(&node.mass)
                && node.momentum.abs().max_element() <= self.limits.momentum
        };
        if let Some(at) = nodes.iter().position(|node| !within(node)) {
            anyhow::bail!(
                "el nodo {} del mundo {} juntó más de lo previsto. Sube los límites, que son {} kg \
                 y {} kg·m/s",
                at % self.grid.world(),
                at / self.grid.world(),
                self.limits.mass,
                self.limits.momentum
            );
        }
        Ok(nodes)
    }
}

/// Bloques por eje. El primer nodo al que llega una partícula nunca es de los dos últimos.
pub(crate) fn blocks(size: [usize; 3]) -> [usize; 3] {
    size.map(|nodes| (nodes - 2).div_ceil(SIDE))
}

/// Una partícula en el orden en que la leen las cuentas: posición, masa y cantidad de movimiento,
/// y las tres columnas de `affine`.
pub(crate) type Packed = [Vec4; FIELDS];

/// Comprueba dónde está cada partícula y las agrupa por mundo y por bloque. También da la primera
/// de cada bloque, y al final la cantidad total.
pub(crate) fn sort(grid: Grid, particles: &[Particle]) -> Result<(Vec<Packed>, Vec<u32>)> {
    grid.check()?;
    ensure!(
        !particles.is_empty() && particles.len().is_multiple_of(grid.worlds),
        "{} partículas no se pueden dividir por igual entre {} mundos",
        particles.len(),
        grid.worlds
    );
    ensure!(
        particles.len() <= i32::MAX as usize / FIELDS,
        "hay {} partículas y el máximo es {}",
        particles.len(),
        i32::MAX as usize / FIELDS
    );
    let per_world = particles.len() / grid.worlds;
    let [bx, by, bz] = blocks(grid.size);
    let last = Vec3::from_array(grid.size.map(|nodes| nodes as f32)) - 1.5;
    let mut starts = vec![0u32; grid.worlds * bx * by * bz + 1];
    let mut own = Vec::with_capacity(particles.len());
    for (i, Particle { position, .. }) in particles.iter().enumerate() {
        // Fuera de estos límites escribiría en otro mundo.
        ensure!(
            position.cmpge(Vec3::splat(0.5)).all() && position.cmplt(last).all(),
            "{}: está en {position}, y tiene que quedar entre 0.5 y {last} para llegar solo a \
             nodos de la rejilla",
            name(i, per_world)
        );
        let [x, y, z] = (position - 0.5).to_array().map(|first| first as usize / SIDE);
        let block = ((i / per_world * bz + z) * by + y) * bx + x;
        starts[block + 1] += 1;
        own.push(block as u32);
    }
    for i in 1..starts.len() {
        starts[i] += starts[i - 1];
    }
    let mut free = starts.clone();
    let mut sorted = vec![[Vec4::ZERO; FIELDS]; particles.len()];
    for (particle, block) in particles.iter().zip(own) {
        let to = &mut free[block as usize];
        sorted[*to as usize] = [
            particle.position.extend(0.0),
            Vec4::from((particle.mass, particle.momentum)),
            Vec4::from((0.0, particle.affine.x_axis)),
            Vec4::from((0.0, particle.affine.y_axis)),
            Vec4::from((0.0, particle.affine.z_axis)),
        ];
        *to += 1;
    }
    Ok((sorted, starts))
}

fn name(particle: usize, per_world: usize) -> String {
    format!("partícula {} del mundo {}", particle % per_world, particle / per_world)
}

/// Lo que una sola partícula puede dar a un nodo tiene que caber en los límites.
fn within(particle: &Particle, limits: Limits) -> Result<()> {
    ensure!(
        (0.0..=limits.mass).contains(&particle.mass),
        "su masa es {} kg y el límite de un nodo, {} kg",
        particle.mass,
        limits.mass
    );
    let affine = particle.affine.abs();
    let most = particle.momentum.abs() + 1.5 * (affine.x_axis + affine.y_axis + affine.z_axis);
    ensure!(
        most.cmple(Vec3::splat(limits.momentum)).all(),
        "puede dar a un nodo {} kg·m/s y el límite es {}",
        most.max_element(),
        limits.momentum
    );
    Ok(())
}

/// Masa y cantidad de movimiento, en ese orden.
type Four = Vector<f32, Const<4>>;
type FourUnits = Vector<i32, Const<4>>;

/// Cómo suma un nodo lo que le llega.
#[cube]
trait Sum: 'static + Send + Sync {
    type Node: CubePrimitive;

    fn add(nodes: &mut [Self::Node], at: usize, what: Four);
}

/// En coma flotante. Nadie más puede estar escribiendo en ese nodo.
struct Plain;

#[cube]
impl Sum for Plain {
    type Node = Vector<f32, Const<4>>;

    fn add(nodes: &mut [Self::Node], at: usize, what: Four) {
        nodes[at] += what;
    }
}

/// En unidades enteras. Otros pueden estar sumando en el mismo nodo.
struct Counted;

#[cube]
impl Sum for Counted {
    type Node = Atomic<i32>;

    fn add(nodes: &mut [Self::Node], at: usize, what: Four) {
        let units = FourUnits::cast_from((what + Four::new(0.5)).floor());
        #[unroll]
        for i in 0..4usize {
            nodes[at * 4 + i].fetch_add(units.extract(i));
        }
    }
}

/// Reparte la partícula `p`. El nodo cero de su mundo es el `first - origin` de `nodes`.
#[cube]
fn particle<S: Sum>(
    particles: &[Four],
    p: usize,
    units: Four,
    nodes: &mut [S::Node],
    first: usize,
    origin: usize,
    row: usize,
    plane: usize,
) {
    let position = particles[p * FIELDS];
    let carried = particles[p * FIELDS + 1] * units;
    let along_x = particles[p * FIELDS + 2] * units;
    let along_y = particles[p * FIELDS + 3] * units;
    let along_z = particles[p * FIELDS + 4] * units;

    let base = (position - Four::new(0.5)).floor();
    let offset = position - base;
    let (x, y, z) = (offset.extract(0usize), offset.extract(1usize), offset.extract(2usize));
    let (wx, wy, wz) = (weights(x), weights(y), weights(z));
    let corner = first
        + usize::cast_from(base.extract(2usize)) * plane
        + usize::cast_from(base.extract(1usize)) * row
        + usize::cast_from(base.extract(0usize))
        - origin;

    #[unroll]
    for k in 0..3usize {
        #[unroll]
        for j in 0..3usize {
            let here =
                carried + along_y * Four::new(j as f32 - y) + along_z * Four::new(k as f32 - z);
            let weight = pick(wy, j) * pick(wz, k);
            #[unroll]
            for i in 0..3usize {
                let what =
                    (here + along_x * Four::new(i as f32 - x)) * Four::new(weight * pick(wx, i));
                S::add(nodes, corner + k * plane + j * row + i, what);
            }
        }
    }
}

/// Pesos de los tres nodos de un eje: la B-spline cuadrática.
#[cube]
fn weights(offset: f32) -> (f32, f32, f32) {
    let (a, b, c) = (1.5 - offset, offset - 1.0, offset - 0.5);
    (0.5 * a * a, 0.75 - b * b, 0.5 * c * c)
}

#[cube]
fn pick(weights: (f32, f32, f32), #[comptime] i: usize) -> f32 {
    if comptime!(i == 0) {
        weights.0
    } else if comptime!(i == 1) {
        weights.1
    } else {
        weights.2
    }
}

/// Los hilos se reparten los bloques de cada color con una cola, porque unos tienen muchas más
/// partículas que otros. Va todo en un lanzamiento, que cuesta más que repartir unas pocas.
#[cube(launch_unchecked)]
fn on_cores(
    particles: &[Four],
    starts: &[u32],
    nodes: &mut [Four],
    nx: usize,
    ny: usize,
    nz: usize,
    bx: usize,
    by: usize,
    bz: usize,
) {
    let (threads, me) = (CUBE_DIM as usize, UNIT_POS as usize);
    let queue = Shared::<[Atomic<u32>]>::new_slice(8usize);
    if me == 0 {
        for color in 0..8usize {
            queue[color].store(0);
        }
    }
    let share = nodes.len().div_ceil(threads);
    for i in me * share..clamp_max((me + 1) * share, nodes.len()) {
        nodes[i] = Four::new(0.0);
    }
    sync_cube();

    let worlds = (starts.len() - 1) / (bx * by * bz);
    let (hx, hy, hz) = (bx.div_ceil(2), by.div_ceil(2), bz.div_ceil(2));
    let blocks = worlds * hx * hy * hz;
    for color in 0..8usize {
        let mut next = queue[color].fetch_add(1) as usize;
        while next < blocks {
            let x = next % hx * 2 + color % 2;
            let y = next / hx % hy * 2 + color / 2 % 2;
            let z = next / (hx * hy) % hz * 2 + color / 4;
            if x < bx && y < by && z < bz {
                let world = next / (hx * hy * hz);
                let block = ((world * bz + z) * by + y) * bx + x;
                for p in starts[block] as usize..starts[block + 1] as usize {
                    let first = world * nx * ny * nz;
                    particle::<Plain>(
                        particles,
                        p,
                        Four::new(1.0),
                        nodes,
                        first,
                        0usize,
                        nx,
                        nx * ny,
                    );
                }
            }
            next = queue[color].fetch_add(1) as usize;
        }
        sync_cube();
    }
}

#[cube(launch_unchecked)]
fn clear(nodes: &mut [FourUnits]) {
    if ABSOLUTE_POS < nodes.len() {
        nodes[ABSOLUTE_POS] = FourUnits::new(0);
    }
}

/// Un grupo de hilos por bloque.
#[cube(launch_unchecked)]
fn on_groups(
    particles: &[Four],
    starts: &[u32],
    nodes: &mut [Atomic<i32>],
    nx: usize,
    ny: usize,
    nz: usize,
    bx: usize,
    by: usize,
    bz: usize,
    mass: f32,
    momentum: f32,
) {
    let block = CUBE_POS;
    if block + 1 >= starts.len() {
        terminate!();
    }
    let (first, last) = (starts[block] as usize, starts[block + 1] as usize);
    if first == last {
        terminate!();
    }
    let world = block / (bx * by * bz);
    let x = block % bx * SIDE;
    let y = block / bx % by * SIDE;
    let z = block / (bx * by) % bz * SIDE;

    let mut near = Shared::<[Atomic<i32>]>::new_slice(NEAR * NEAR * NEAR * 4);
    let (threads, me) = (CUBE_DIM as usize, UNIT_POS as usize);
    let mut i = me;
    while i < NEAR * NEAR * NEAR * 4 {
        near[i].store(0);
        i += threads;
    }
    sync_cube();

    let mut units = Four::new(momentum);
    units.insert(0usize, mass);
    let origin = (z * NEAR + y) * NEAR + x;
    let mut p = first + me;
    while p < last {
        particle::<Counted>(particles, p, units, &mut near, 0usize, origin, NEAR, NEAR * NEAR);
        p += threads;
    }
    sync_cube();

    let mut i = me;
    while i < NEAR * NEAR * NEAR * 4 {
        let sum = near[i].load();
        // Los nodos del borde que no existen nunca reciben nada.
        if sum != 0 {
            let node = i / 4;
            let to = ((world * nz + z + node / (NEAR * NEAR)) * ny + y + node / NEAR % NEAR) * nx
                + x
                + node % NEAR;
            nodes[to * 4 + i % 4].fetch_add(sum);
        }
        i += threads;
    }
}
