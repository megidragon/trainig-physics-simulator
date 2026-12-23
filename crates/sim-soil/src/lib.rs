//! Capa de suelo. Nivel S1: la fuerza que opone un suelo granular seco, como la arena, a lo que
//! se hunde o se arrastra en él.
//!
//! La superficie de cada cuerpo se divide en placas, y cada una recibe la fuerza de la ley
//! [`Grains`]: depende de hacia dónde mira, hacia dónde avanza y a qué profundidad está. La capa
//! no guarda ningún estado del suelo, así que no quedan huellas ni túneles.
//!
//! # Del cálculo al tick
//!
//! La ley dice cuánto resiste el suelo a lo que se mueve, y no depende de la rapidez. Tal cual,
//! no alcanza: un cuerpo en reposo temblaría, y uno liviano saldría despedido. Falta la otra
//! mitad, que es la de cualquier rozamiento seco: **si el suelo puede detener al cuerpo, lo
//! detiene y nada más**.
//!
//! Para eso hay que saber qué lo empuja, y una capa no ve el peso ni lo que tiran las
//! articulaciones. Se deduce: lo que cambió la velocidad en el último tick, menos lo que hizo el
//! suelo, es la carga. Por eso la capa recuerda una velocidad por cuerpo.
//!
//! La cuenta usa la masa de cada cuerpo suelto. Unido a otros es más difícil de mover, nunca
//! menos, así que la fuerza calculada queda siempre del lado estable.

mod law;
mod plates;

use std::ops::Range;

use anyhow::ensure;
use glam::{Mat3, Quat, Vec3};
use rayon::prelude::*;
use sim_core::{Kind, Layer, LayerContext, Param, ParamKind, RigidInfo, Spec, WrenchBatch};

pub use law::Grains;
pub use plates::Plate;

/// Cuánto pesa la carga al decidir hacia dónde se mueve un cuerpo. En uno que avanza no se
/// nota. En uno quieto, la velocidad es ruido y la carga dice hacia dónde cedería.
const LEAN: f32 = 0.02;

/// Cuánto tarda en aflojar bajo un cuerpo que se separa, en m/s². Deja de empujar a los que se
/// alejan más rápido que esto por la duración del tick. Unas veces la gravedad es lo bastante
/// poco como para no rebotar, y lo bastante como para no soltar a uno en reposo.
const RELEASE: f32 = 50.0;

/// La capa de arena, como pieza elegible en un experimento.
pub fn sand() -> Kind<dyn Layer> {
    let friction = ParamKind::Number { min: Some(0.0), max: Some(0.9), integer: false };
    let spec = Spec {
        id: "arena".into(),
        name: "Arena".into(),
        help: "Suelo granular y seco que resiste lo que se hunde o se arrastra en él".into(),
        params: vec![
            Param::new("altura", "Altura", ParamKind::ANY)
                .default(0.0)
                .unit("m")
                .help("Dónde está la superficie. Debajo es todo arena, hasta el suelo rígido"),
            Param::new("densidad", "Densidad", ParamKind::POSITIVE)
                .default(1500.0)
                .unit("kg/m³")
                .help("Con los huecos entre granos incluidos"),
            Param::new("friccion_interna", "Fricción interna", friction)
                .default(0.6)
                .help("Entre granos: la tangente del ángulo de reposo. Es lo que más endurece"),
            Param::new("friccion", "Fricción con el cuerpo", ParamKind::POSITIVE)
                .default(0.4)
                .help("Nunca supera a la interna"),
        ],
    };
    Kind::new(spec, |params, info| -> anyhow::Result<Box<dyn Layer>> {
        let grains = Grains::new(
            params.number("densidad") as f32,
            params.number("friccion_interna") as f32,
            params.number("friccion") as f32,
        );
        Ok(Box::new(Sand::new(grains, params.number("altura") as f32, info)))
    })
    .expect("la descripción incluida es válida")
}

/// Un suelo granular horizontal y sin fondo.
pub struct Sand {
    grains: Grains,
    /// Altura de la superficie, en metros.
    height: f32,
    plates: Vec<Plate>,
    bodies: Vec<Buried>,
    /// Por mundo y cuerpo, la velocidad con la que quedaría si solo lo empujara el suelo.
    expected: Vec<Twist>,
}

/// Un cuerpo que puede hundirse.
struct Buried {
    body: usize,
    shapes: Vec<Extent>,
    /// Distancia del centro de masa a su punto más lejano.
    reach: f32,
    mass: f32,
    /// Respecto del centro de masa, en los ejes del cuerpo.
    inertia: Mat3,
    inverse: Mat3,
}

/// Una forma y hasta dónde llega, para saltear entera la que está fuera del suelo.
struct Extent {
    center: Vec3,
    reach: f32,
    plates: Range<usize>,
}

impl Extent {
    fn new(center: Vec3, plates: Range<usize>, all: &[Plate]) -> Self {
        let far = |p: &Plate| p.center.distance(center) + p.radius;
        Self { center, reach: all[plates.clone()].iter().map(far).fold(0.0, f32::max), plates }
    }
}

/// Velocidad lineal y angular, o fuerza y torque.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Twist {
    linear: Vec3,
    angular: Vec3,
}

impl Twist {
    const ZERO: Self = Self { linear: Vec3::ZERO, angular: Vec3::ZERO };
    /// Todavía no se vio al cuerpo.
    const UNKNOWN: Self = Self { linear: Vec3::NAN, angular: Vec3::NAN };

    fn plus(self, other: Self, scale: f32) -> Self {
        Self {
            linear: self.linear + scale * other.linear,
            angular: self.angular + scale * other.angular,
        }
    }

    fn times(self, scale: f32) -> Self {
        Self::ZERO.plus(self, scale)
    }

    /// Sin lo que no llega a ser movimiento. En un cuerpo quieto quedan velocidades de 1e-45, y
    /// con números tan chicos el procesador calcula varias veces más lento.
    fn settled(self) -> Self {
        let clean = |v: Vec3| Vec3::select(v.abs().cmplt(Vec3::splat(1e-20)), Vec3::ZERO, v);
        Self { linear: clean(self.linear), angular: clean(self.angular) }
    }

    fn dot(self, other: Self) -> f32 {
        self.linear.dot(other.linear) + self.angular.dot(other.angular)
    }
}

impl Sand {
    /// Divide en placas las formas visibles de los cuerpos móviles de `info`.
    pub fn new(grains: Grains, height: f32, info: &RigidInfo) -> Self {
        let mut plates = Vec::new();
        let mut bodies = Vec::new();
        for (index, body) in info.bodies.iter().enumerate() {
            if !body.movable || body.mass <= 0.0 {
                continue;
            }
            let geoms = || info.geoms.iter().filter(move |g| g.body == index && g.visible);
            let mut shapes = Vec::new();
            for geom in geoms() {
                let start = plates.len();
                plates.extend(plates::default_plates(geom));
                if plates.len() > start {
                    let center = Vec3::from(geom.offset);
                    shapes.push(Extent::new(center, start..plates.len(), &plates));
                }
            }
            if shapes.is_empty() {
                continue;
            }
            // La inercia no llega hasta las capas: se deduce de las formas.
            let (mut volume, mut inertia) = (0.0, Mat3::ZERO);
            for geom in geoms() {
                let (part, own) = plates::solid(geom);
                let r = Vec3::from(geom.offset);
                let away = Mat3::from_diagonal(Vec3::splat(r.length_squared()))
                    - Mat3::from_cols(r * r.x, r * r.y, r * r.z);
                volume += part;
                inertia += part * (own + away);
            }
            let inertia = inertia * (body.mass as f32 / volume);
            bodies.push(Buried {
                body: index,
                reach: shapes.iter().map(|s| s.center.length() + s.reach).fold(0.0, f32::max),
                shapes,
                mass: body.mass as f32,
                inertia,
                inverse: inertia.inverse(),
            });
        }
        let expected = vec![Twist::UNKNOWN; info.worlds * bodies.len()];
        Self { grains, height, plates, bodies, expected }
    }
}

impl Layer for Sand {
    fn step(&mut self, ctx: &LayerContext, wrench: &mut WrenchBatch) -> anyhow::Result<()> {
        if self.bodies.is_empty() {
            return Ok(());
        }
        let Self { grains, height, plates, bodies, expected } = self;
        let (state, dt) = (ctx.bodies, ctx.dt as f32);
        wrench
            .values
            .par_chunks_mut(wrench.bodies)
            .zip(expected.par_chunks_mut(bodies.len()))
            .with_min_len(4)
            .enumerate()
            .for_each(|(world, (row, expected))| {
                for (b, expected) in bodies.iter().zip(expected) {
                    let i = world * state.bodies + b.body;
                    let twist =
                        Twist { linear: state.linear[i].into(), angular: state.angular[i].into() };
                    let depth = *height - state.com[i][2];
                    if depth <= -b.reach {
                        *expected = twist;
                        continue;
                    }
                    let [w, x, y, z] = state.rotation[i];
                    let rotation = Mat3::from_quat(Quat::from_xyzw(x, y, z, w));
                    let pose = Pose { rotation, depth, heavier: state.mass[world] };
                    let load = if expected.linear.is_nan() {
                        Twist::ZERO
                    } else {
                        twist.plus(*expected, -1.0)
                    };
                    let force = b.resist(grains, plates, &pose, twist, load, dt);
                    *expected = twist.plus(b.accelerate(&pose, force), dt);
                    for k in 0..3 {
                        row[b.body][k] += force.linear[k];
                        row[b.body][k + 3] += force.angular[k];
                    }
                }
            });
        Ok(())
    }

    fn reset(&mut self) {
        self.expected.fill(Twist::UNKNOWN);
    }

    fn restart(&mut self, world: usize) {
        let n = self.bodies.len();
        self.expected[world * n..(world + 1) * n].fill(Twist::UNKNOWN);
    }

    fn save(&self) -> Vec<u8> {
        let values = self.expected.iter().flat_map(|t| [t.linear, t.angular]);
        values.flat_map(|v| v.to_array()).flat_map(f32::to_le_bytes).collect()
    }

    fn restore(&mut self, state: &[u8]) -> anyhow::Result<()> {
        let expected = self.expected.len() * 24;
        ensure!(
            state.len() == expected,
            "el estado de la arena ocupa {} bytes y se esperaban {expected}",
            state.len()
        );
        for (twist, bytes) in self.expected.iter_mut().zip(state.as_chunks::<24>().0) {
            let value = |k: usize| f32::from_le_bytes(bytes[4 * k..][..4].try_into().unwrap());
            twist.linear = Vec3::new(value(0), value(1), value(2));
            twist.angular = Vec3::new(value(3), value(4), value(5));
        }
        Ok(())
    }
}

/// Dónde está un cuerpo.
struct Pose {
    rotation: Mat3,
    /// Del centro de masa, bajo la superficie.
    depth: f32,
    /// Cuánto se multiplica su masa en este mundo.
    heavier: f32,
}

impl Buried {
    /// La fuerza del suelo en este tick. `load` es cuánto cambia la velocidad por tick lo demás.
    fn resist(
        &self,
        grains: &Grains,
        plates: &[Plate],
        pose: &Pose,
        twist: Twist,
        load: Twist,
        dt: f32,
    ) -> Twist {
        // Lo que haría falta para que el cuerpo termine el tick quieto.
        let free = twist.plus(load, 1.0);
        let stop = self.momentum(pose, free).times(-1.0 / dt);
        let mut toward = twist.plus(load, LEAN);
        if stop.dot(toward) > 0.0 {
            // La carga da vuelta el movimiento antes de que termine el tick.
            toward = free;
        }
        let flow = resistance(grains, plates, &self.shapes, pose, toward.settled());
        if -stop.dot(toward) <= -flow.dot(toward) {
            // La arena no devuelve lo que la hundió: afloja en cuanto el cuerpo se separa.
            let size = (stop.dot(self.accelerate(pose, stop)) * self.mass * pose.heavier).sqrt();
            let away = if size > 0.0 { stop.dot(twist) / size } else { 0.0 };
            return stop.times(1.0 - (away / (RELEASE * dt)).clamp(0.0, 1.0));
        }
        // El suelo cede. Aun así, no puede empujar más allá de donde el cuerpo se frena.
        let bend = flow.dot(self.accelerate(pose, flow)) * dt;
        let share = if bend > 0.0 { (-flow.dot(free) / bend).clamp(0.0, 1.0) } else { 0.0 };
        flow.times(share)
    }

    fn momentum(&self, pose: &Pose, twist: Twist) -> Twist {
        let local = pose.rotation.transpose() * twist.angular;
        Twist { linear: self.mass * twist.linear, angular: pose.rotation * (self.inertia * local) }
            .times(pose.heavier)
    }

    fn accelerate(&self, pose: &Pose, force: Twist) -> Twist {
        let local = pose.rotation.transpose() * force.angular;
        Twist { linear: force.linear / self.mass, angular: pose.rotation * (self.inverse * local) }
            .times(1.0 / pose.heavier)
    }
}

/// La fuerza de la ley sobre un cuerpo entero que se mueve con `twist`.
///
/// Se calcula en los ejes del cuerpo, donde las placas no se mueven.
fn resistance(
    grains: &Grains,
    plates: &[Plate],
    shapes: &[Extent],
    pose: &Pose,
    twist: Twist,
) -> Twist {
    let local = pose.rotation.transpose();
    let up = local.z_axis;
    let (linear, angular) = (local * twist.linear, local * twist.angular);
    let mut total = Twist::ZERO;
    let wet = shapes.iter().filter(|s| pose.depth - s.center.dot(up) > -s.reach);
    for plate in wet.flat_map(|s| &plates[s.plates.clone()]) {
        let column = plate.column(pose.depth - plate.center.dot(up), plate.normal.dot(up));
        let velocity = linear + angular.cross(plate.center);
        if column <= 0.0 || plate.normal.dot(velocity) < 0.0 {
            continue;
        }
        let Some(direction) = velocity.try_normalize() else { continue };
        let force = column * grains.stress(plate.normal, direction, up);
        total.linear += force;
        total.angular += plate.center.cross(force);
    }
    Twist { linear: pose.rotation * total.linear, angular: pose.rotation * total.angular }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use sim_core::{Body, BodyBatch, Geom, Shape, rng};

    use super::*;

    const SHAPES: [(Shape, [f32; 3]); 7] = [
        (Shape::Sphere, [0.05, 0.0, 0.0]),
        (Shape::Ellipsoid, [0.03, 0.05, 0.08]),
        (Shape::Box, [0.05, 0.05, 0.05]),
        (Shape::Box, [0.02, 0.05, 0.1]),
        (Shape::Cylinder, [0.03, 0.06, 0.0]),
        (Shape::Cylinder, [0.06, 0.01, 0.0]),
        (Shape::Capsule, [0.02, 0.1, 0.0]),
    ];

    fn geom(shape: Shape, size: [f32; 3]) -> Geom {
        let (offset, rotation) = ([0.01, -0.02, 0.03], [0.5, 0.5, -0.5, 0.5]);
        Geom { shape, body: 1, size, color: [1.0; 4], offset, rotation, visible: true }
    }

    fn vector(key: u64) -> Vec3 {
        Vec3::from_array([0, 1, 2].map(|k| rng::symmetric(7, &[key, k]) as f32))
    }

    #[test]
    fn plates_cover_the_whole_surface() {
        for (shape, size) in SHAPES {
            let geom = geom(shape, size);
            let plates = plates::default_plates(&geom);
            let area: f32 = plates.iter().map(|p| p.area).sum();
            // En una superficie cerrada las normales se compensan, y ∮x·n dA es el triple del
            // volumen. Los trozos planos no llegan a dar una forma curva exacta.
            let open: Vec3 = plates.iter().map(|p| p.area * p.normal).sum();
            assert!(open.length() < 1e-5 * area, "{shape:?} queda abierta: {open}");
            let center = Vec3::from(geom.offset);
            let volume: f32 =
                plates.iter().map(|p| p.area * p.normal.dot(p.center - center) / 3.0).sum();
            let (expected, _) = plates::solid(&geom);
            assert!((volume / expected - 1.0).abs() < 0.03, "{shape:?}: {volume} y {expected}");
            assert!(plates.iter().all(|p| (p.normal.length() - 1.0).abs() < 1e-5));
        }
        let sphere = plates::default_plates(&geom(Shape::Sphere, [0.05, 0.0, 0.0]));
        let area: f32 = sphere.iter().map(|p| p.area).sum();
        assert!((area / (4.0 * PI * 0.0025) - 1.0).abs() < 1e-4);
    }

    /// Dividir más fino no cambia la fuerza de un cuerpo hundido.
    #[test]
    fn the_division_is_fine_enough() {
        let grains = Grains::new(1500.0, 0.6, 0.4);
        for (shape, size) in SHAPES {
            let geom = geom(shape, size);
            let (used, fine) = (plates::default_plates(&geom), plates::plates(&geom, 24));
            let mut error = 0.0;
            for i in 0..100 {
                let axis = vector(3 * i).normalize();
                let rotation = Mat3::from_axis_angle(axis, i as f32);
                let pose = Pose { rotation, depth: 0.3, heavier: 1.0 };
                let twist = Twist { linear: vector(3 * i + 1), angular: 5.0 * vector(3 * i + 2) };
                let [a, b] = [&used, &fine].map(|p| {
                    let whole = [Extent::new(Vec3::ZERO, 0..p.len(), p)];
                    resistance(&grains, p, &whole, &pose, twist).linear
                });
                error += (a - b).length_squared() / b.length_squared() / 100.0;
            }
            assert!(error.sqrt() < 0.03, "{shape:?}: {:.1} %", 100.0 * error.sqrt());
        }
    }

    /// Lo que la física le exige a la ley, sea cual sea el ajuste.
    #[test]
    fn grains_push_rub_and_never_pull() {
        for surface in [0.1, 0.4, 0.9] {
            let grains = Grains::new(1500.0, 0.6, surface);
            for i in 0..5000 {
                let (normal, direction) =
                    (vector(2 * i).normalize(), vector(2 * i + 1).normalize());
                let stress = grains.stress(normal, direction, Vec3::Z);
                if normal.dot(direction) < 0.0 {
                    assert_eq!(stress, Vec3::ZERO, "resiste la cara que se aleja");
                    continue;
                }
                let push = -stress.dot(normal);
                let rub = (stress + push * normal).length();
                let small = 1e-5 * grains.strength;
                assert!(push >= -small, "tira de la placa: {normal} {direction}");
                assert!(rub <= surface.min(0.6) * push + small, "{normal} {direction}");
                // Girar todo alrededor de la vertical gira la fuerza.
                let turn = Quat::from_rotation_z(1.0);
                let turned = grains.stress(turn * normal, turn * direction, Vec3::Z);
                assert!((turned - turn * stress).length() < small);
            }
        }
    }

    fn sphere(worlds: usize) -> (Sand, RigidInfo) {
        let bodies = vec![Body::default(), Body { mass: 1.0, movable: true, ..Body::default() }];
        let geoms = vec![geom(Shape::Sphere, [0.05, 0.0, 0.0])];
        let info = RigidInfo { worlds, dt: 0.002, bodies, geoms, ..RigidInfo::default() };
        (Sand::new(Grains::new(1500.0, 0.6, 0.4), 0.0, &info), info)
    }

    #[test]
    fn remembers_each_world_apart() {
        let (mut sand, info) = sphere(3);
        let fresh = sand.save();
        let mut bodies = BodyBatch::new(3, 2);
        bodies.com.fill([0.0, 0.0, -0.2]);
        bodies.linear.fill([0.1, 0.0, -0.3]);
        let ctx = LayerContext { tick: 0, dt: info.dt, seed: 0, info: &info, bodies: &bodies };
        let step = |sand: &mut Sand| {
            let mut wrench = WrenchBatch::new(3, 2);
            sand.step(&ctx, &mut wrench).unwrap();
            wrench.values
        };
        let first = step(&mut sand);
        assert!(first[1][2] > 0.0 && first[0] == [0.0; 6], "{first:?}");
        let state = sand.save();
        let second = step(&mut sand);
        assert_ne!(first, second, "no recuerda nada");
        sand.restore(&state).unwrap();
        assert_eq!(step(&mut sand), second);

        sand.restart(1);
        let third = step(&mut sand);
        assert_eq!(third[3], first[3], "el mundo reiniciado no empezó de nuevo");
        assert_eq!(third[1], third[5]);
        assert_ne!(third[1], first[1], "se reiniciaron también los demás");

        let before = sand.save();
        assert!(sand.restore(&state[1..]).is_err());
        assert_eq!(sand.save(), before, "un estado inválido cambió algo");
        sand.reset();
        assert_eq!(sand.save(), fresh);
    }

    /// Una bola que apenas toca la arena, con cualquier velocidad y cualquier carga: la fuerza
    /// nunca pasa de lo que ese contacto puede dar. En el aire no hay ninguna.
    #[test]
    fn never_exceeds_the_law() {
        let (mut sand, info) = sphere(1);
        let mut bodies = BodyBatch::new(1, 2);
        let mut step = |height: f32, velocities: [Vec3; 2]| {
            bodies.com[1] = [0.0, 0.0, height];
            let mut wrench = WrenchBatch::new(1, 2);
            sand.reset();
            for velocity in velocities {
                bodies.linear[1] = velocity.into();
                wrench = WrenchBatch::new(1, 2);
                let ctx =
                    LayerContext { tick: 0, dt: info.dt, seed: 0, info: &info, bodies: &bodies };
                sand.step(&ctx, &mut wrench).unwrap();
            }
            Vec3::from_slice(&wrench.values[1][..3]).length()
        };
        // El punto más bajo queda 2 cm por debajo del centro de masa.
        let most = step(0.0, [-Vec3::Z, -Vec3::Z]);
        for i in 0..2000 {
            let velocities = [0.1 * vector(2 * i), 0.1 * vector(2 * i + 1)];
            assert_eq!(step(0.06, velocities), 0.0, "en el aire, con {velocities:?}");
            assert!(step(0.0195, velocities) < 0.05 * most, "con {velocities:?}");
        }
    }

    #[test]
    fn nothing_happens_above_the_surface() {
        let (mut sand, info) = sphere(1);
        let mut bodies = BodyBatch::new(1, 2);
        bodies.com[1] = [0.0, 0.0, 0.2];
        bodies.linear[1] = [1.0, 0.0, -3.0];
        let ctx = LayerContext { tick: 0, dt: info.dt, seed: 0, info: &info, bodies: &bodies };
        let mut wrench = WrenchBatch::new(1, 2);
        sand.step(&ctx, &mut wrench).unwrap();
        assert_eq!(wrench.values, [[0.0; 6]; 2]);
    }
}
