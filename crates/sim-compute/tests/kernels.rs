//! Los kernels contra la teoría y contra las mismas cuentas escritas a mano, en cada destino
//! que tenga el equipo.

use std::{env, f32::consts::PI, thread};

use glam::{Mat3, Vec3};
use sim_compute::{Compute, Grid, Heat, Limits, Node, Particle, Scatter, Target, by_hand};
use sim_core::rng;

/// Cuánto puede alejarse un kernel de la cuenta a mano, en proporción a lo más grande que maneja.
const TOLERANCE: f32 = 1e-5;

/// Falla si falta la CPU, salvo donde no se puede enlazar, o la GPU cuando se pidió Vulkan. Lo
/// demás que falte se avisa y no se comprueba.
fn targets() -> Vec<Compute> {
    let threads = thread::available_parallelism().unwrap().get().min(4);
    let asked = env::var("WGPU_BACKEND").is_ok_and(|backend| backend == "vulkan");
    let needed =
        [(Target::Cpu(threads), has_cpu()), (Target::Vulkan, asked), (Target::Cuda, false)];
    let open = |(target, needed)| match Compute::open(target) {
        Ok(compute) => Some(compute),
        Err(error) if needed => panic!("{error:#}"),
        Err(error) => {
            eprintln!("sin comprobar: {error:#}");
            None
        }
    };
    needed.into_iter().filter_map(open).collect()
}

fn has_cpu() -> bool {
    !cfg!(all(windows, target_env = "gnu"))
}

/// Uniforme en `[0, 1)`.
fn random(key: &[u64]) -> f32 {
    (rng::hash(7, key) >> 40) as f32 / (1u64 << 24) as f32
}

fn vector(key: u64, i: u64) -> Vec3 {
    Vec3::from_array([0, 1, 2].map(|axis| random(&[key, i, axis])))
}

/// Partículas repartidas al azar por toda la rejilla, hasta los bordes.
fn particles(grid: Grid, per_world: usize) -> Vec<Particle> {
    let room = Vec3::from_array(grid.size.map(|nodes| nodes as f32 - 2.001));
    let signed = |key, i| 2.0 * vector(key, i) - 1.0;
    (0..(grid.worlds * per_world) as u64)
        .map(|i| {
            let mass = 0.5 + random(&[9, i]);
            Particle {
                position: 0.5 + vector(0, i) * room,
                mass,
                momentum: mass * signed(1, i),
                affine: mass * Mat3::from_cols(signed(2, i), signed(3, i), signed(4, i)),
            }
        })
        .collect()
}

const ROOMY: Limits = Limits { mass: 256.0, momentum: 256.0 };

fn difference(a: &[Node], b: &[Node]) -> f32 {
    let each = |(a, b): (&Node, &Node)| {
        (a.mass - b.mass).abs().max((a.momentum - b.momentum).abs().max_element())
    };
    a.iter().zip(b).map(each).fold(0.0, f32::max)
}

#[test]
fn heat_gives_the_same_as_by_hand() {
    let grid = Grid { worlds: 3, size: [13, 9, 7] };
    let first: Vec<f32> = (0..grid.nodes()).map(|i| 100.0 * random(&[i as u64])).collect();
    let rates = [0.02, 0.1, 0.16];
    let (mut expected, mut next) = (first.clone(), first.clone());
    for _ in 0..11 {
        by_hand::heat(grid, &expected, &mut next, &rates);
        std::mem::swap(&mut expected, &mut next);
    }
    for compute in targets() {
        // De a tandas pares e impares, porque los datos van y vienen entre dos arreglos.
        let mut heat = Heat::new(&compute, grid, &first, &rates).unwrap();
        for steps in [1, 6, 0, 3, 1] {
            heat.step(steps).unwrap();
        }
        let found = heat.read().unwrap();
        let worst = found.iter().zip(&expected).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(worst < 100.0 * TOLERANCE, "{} se aleja {worst} °C", compute.target());
    }
}

/// Una onda que se anula en las paredes conserva su forma, y cada paso la achica en un factor que
/// se conoce exactamente.
#[test]
fn a_wave_fades_as_the_theory_says() {
    let grid = Grid { worlds: 2, size: [17, 12, 9] };
    let [nx, ny, nz] = grid.size;
    let angle = |i: usize, nodes: usize| PI * i as f32 / (nodes - 1) as f32;
    let wave = |i: usize, nodes: usize| {
        if i == nodes - 1 { 0.0 } else { angle(i, nodes).sin() }
    };
    let first: Vec<f32> = (0..grid.nodes())
        .map(|i| wave(i % nx, nx) * wave(i / nx % ny, ny) * wave(i / (nx * ny) % nz, nz))
        .collect();
    let (rates, steps) = ([0.05, 0.15], 40);
    let kept = rates.map(|rate| {
        let lost: f32 =
            [nx, ny, nz].map(|nodes| (angle(1, nodes) / 2.0).sin().powi(2)).iter().sum();
        (1.0 - 4.0 * rate * lost).powi(steps)
    });
    for compute in targets() {
        let mut heat = Heat::new(&compute, grid, &first, &rates).unwrap();
        heat.step(steps as u32).unwrap();
        for (i, (now, first)) in heat.read().unwrap().iter().zip(&first).enumerate() {
            let expected = first * kept[i / grid.world()];
            let target = compute.target();
            assert!(
                (now - expected).abs() < TOLERANCE,
                "{target}, nodo {i}: {now} y no {expected}"
            );
        }
    }
}

#[test]
fn scatter_gives_the_same_as_by_hand() {
    // Tamaños que no son múltiplo del bloque, para que haya bloques incompletos.
    for size in [[14, 11, 19], [8, 16, 12], [3, 3, 3]] {
        let grid = Grid { worlds: 3, size };
        let particles = particles(grid, 8 * grid.world());
        let mut expected = vec![Node::default(); grid.nodes()];
        by_hand::Scatter::new(grid, &particles).unwrap().run(&mut expected);
        let most = expected.iter().map(|node| node.mass).fold(0.0, f32::max);
        for compute in targets() {
            let mut scatter = Scatter::new(&compute, grid, &particles, ROOMY).unwrap();
            // Repetirlo tiene que dar lo mismo: la rejilla se vacía cada vez.
            scatter.run();
            let once = scatter.read().unwrap();
            scatter.run();
            assert_eq!(once, scatter.read().unwrap(), "{} no se repite", compute.target());
            let worst = difference(&once, &expected);
            assert!(worst < most * TOLERANCE, "{} se aleja {worst} kg", compute.target());
        }
    }
}

#[test]
fn scatter_keeps_mass_and_momentum() {
    let grid = Grid { worlds: 2, size: [12, 10, 9] };
    let particles = particles(grid, 5000);
    for compute in targets() {
        let mut scatter = Scatter::new(&compute, grid, &particles, ROOMY).unwrap();
        scatter.run();
        let nodes = scatter.read().unwrap();
        for (nodes, particles) in nodes.chunks(grid.world()).zip(particles.chunks(5000)) {
            let given: f32 = particles.iter().map(|p| p.mass).sum();
            let kept: f32 = nodes.iter().map(|node| node.mass).sum();
            assert!((given - kept).abs() < given * TOLERANCE, "{given} kg y quedan {kept}");
            let given: Vec3 = particles.iter().map(|p| p.momentum).sum();
            let kept: Vec3 = nodes.iter().map(|node| node.momentum).sum();
            // Se compara con la masa: las cantidades de movimiento casi se anulan entre sí.
            let lost = (given - kept).length() / 5000.0;
            assert!(lost < TOLERANCE, "{given} kg·m/s y quedan {kept}");
        }
    }
}

/// Como en el resto del simulador, un mundo da lo mismo solo que acompañado.
#[test]
fn worlds_do_not_touch_each_other() {
    let grid = Grid { worlds: 3, size: [9, 14, 10] };
    let alone = Grid { worlds: 1, ..grid };
    let first: Vec<f32> = (0..grid.nodes()).map(|i| random(&[i as u64])).collect();
    let rates = [0.02, 0.1, 0.16];
    let particles = particles(grid, 4000);
    for compute in targets() {
        let mut heat = Heat::new(&compute, grid, &first, &rates).unwrap();
        heat.step(9).unwrap();
        let mut scatter = Scatter::new(&compute, grid, &particles, ROOMY).unwrap();
        scatter.run();
        let (warm, nodes) = (heat.read().unwrap(), scatter.read().unwrap());
        for world in 0..grid.worlds {
            let own = world * grid.world()..(world + 1) * grid.world();
            let mut heat =
                Heat::new(&compute, alone, &first[own.clone()], &rates[world..][..1]).unwrap();
            heat.step(9).unwrap();
            assert_eq!(heat.read().unwrap(), warm[own.clone()], "{}", compute.target());
            let particles = &particles[world * 4000..][..4000];
            let mut scatter = Scatter::new(&compute, alone, particles, ROOMY).unwrap();
            scatter.run();
            assert_eq!(scatter.read().unwrap(), nodes[own], "{}", compute.target());
        }
    }
}

#[test]
fn threads_do_not_change_the_result() {
    if !has_cpu() {
        return eprintln!("sin comprobar: este ejecutable no incluye el modo de CPU");
    }
    let grid = Grid { worlds: 2, size: [13, 10, 11] };
    let first: Vec<f32> = (0..grid.nodes()).map(|i| random(&[i as u64])).collect();
    let particles = particles(grid, 4000);
    let run = |threads| {
        let compute = Compute::open(Target::Cpu(threads)).unwrap();
        let mut heat = Heat::new(&compute, grid, &first, &[0.1, 0.05]).unwrap();
        heat.step(15).unwrap();
        let mut scatter = Scatter::new(&compute, grid, &particles, ROOMY).unwrap();
        scatter.run();
        (heat.read().unwrap(), scatter.read().unwrap())
    };
    let one = run(1);
    for threads in 2..=thread::available_parallelism().unwrap().get().min(5) {
        assert!(run(threads) == one, "con {threads} hilos cambia el resultado");
    }
}

#[test]
fn errors_say_what_happened() {
    let grid = Grid { worlds: 2, size: [8, 8, 8] };
    let one = Particle {
        position: Vec3::splat(4.0),
        mass: 1.0,
        momentum: Vec3::ZERO,
        affine: Mat3::ZERO,
    };
    let told = |result: anyhow::Result<()>, text: &str| {
        let error = format!("{:#}", result.unwrap_err());
        assert!(error.contains(text), "«{error}» no dice «{text}»");
    };
    for compute in targets() {
        let heat = |grid, cells, rate| {
            Heat::new(&compute, grid, &vec![0.0; cells], &[0.1, rate]).map(drop)
        };
        told(heat(grid, 9, 0.1), "9 temperaturas para 1024 nodos");
        told(heat(grid, 1024, 0.2), "en el mundo 1");
        told(heat(Grid { size: [8, 2, 8], ..grid }, 256, 0.1), "8 × 2 × 8");

        let scatter = |particles: &[Particle], mass| {
            let limits = Limits { mass, momentum: 1.0 };
            let mut scatter = Scatter::new(&compute, grid, particles, limits)?;
            scatter.run();
            scatter.read().map(drop)
        };
        told(scatter(&[one; 3], 9.0), "3 partículas");
        let outside = Particle { position: Vec3::new(4.0, 6.5, 4.0), ..one };
        told(scatter(&[one, one, one, outside], 9.0), "partícula 1 del mundo 1: está en");
        let lost = Particle { position: Vec3::NAN, ..one };
        told(scatter(&[lost, one], 9.0), "partícula 0 del mundo 0: está en");
        let fast = Particle { momentum: Vec3::X, affine: Mat3::IDENTITY, ..one };
        told(scatter(&[one, fast], 9.0), "puede dar a un nodo 2.5");
        // Cada partícula cabe, pero no todas juntas en el mismo nodo.
        told(scatter(&[one; 12], 1.0), "Sube los límites");
        scatter(&[one; 12], 9.0).unwrap();
    }
    if has_cpu() {
        for threads in [0, 100_000] {
            told(Compute::open(Target::Cpu(threads)).map(drop), "en este equipo pueden ser");
        }
    }
}
