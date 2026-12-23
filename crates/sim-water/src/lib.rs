//! Agua con superficie plana, corriente uniforme y empuje de Arquímedes.
//! Las formas visibles desplazan agua por separado. Se supone que no se solapan.

mod immersion;

use glam::{DQuat, DVec3};
use rayon::prelude::*;
use sim_core::{Kind, Layer, LayerContext, Param, ParamKind, RigidInfo, Spec, WrenchBatch};

use immersion::Solid;

/// La capa elegible en el panel y en los experimentos.
pub fn water() -> Kind<dyn Layer> {
    let spec = Spec {
        id: "agua".into(),
        name: "Agua".into(),
        help: "Flotación y arrastre por debajo de una superficie plana".into(),
        params: vec![
            Param::new("nivel", "Nivel", ParamKind::ANY)
                .default(0.0)
                .unit("m")
                .help("Altura de la superficie en el eje z"),
            Param::new("corriente", "Corriente", ParamKind::Vector { len: 3 })
                .default([0.0; 3])
                .unit("m/s")
                .help("Velocidad del agua en los ejes x, y, z"),
            Param::new("densidad", "Densidad", ParamKind::POSITIVE).default(1000.0).unit("kg/m³"),
            Param::new("arrastre", "Arrastre", ParamKind::POSITIVE)
                .default(0.47)
                .help("Coeficiente de arrastre. Cero apaga el freno"),
            Param::new("gravedad", "Gravedad", ParamKind::POSITIVE)
                .default(9.81)
                .unit("m/s²")
                .help("Magnitud de la gravedad vertical del modelo"),
        ],
    };
    Kind::new(spec, |params, info| -> anyhow::Result<Box<dyn Layer>> {
        Ok(Box::new(Water {
            level: params.number("nivel"),
            current: params.vector::<3>("corriente").into(),
            density: params.number("densidad"),
            drag: params.number("arrastre"),
            gravity: params.number("gravedad"),
            parts: parts(info),
        }))
    })
    .expect("la descripción incluida es válida")
}

struct Water {
    level: f64,
    current: DVec3,
    density: f64,
    drag: f64,
    gravity: f64,
    parts: Vec<Part>,
}

struct Part {
    body: usize,
    offset: DVec3,
    rotation: DQuat,
    solid: Solid,
    mass: f64,
}

fn rotation([w, x, y, z]: [f32; 4]) -> DQuat {
    DQuat::from_xyzw(x.into(), y.into(), z.into(), w.into()).normalize()
}

fn parts(info: &RigidInfo) -> Vec<Part> {
    let mut volumes = vec![0.0; info.bodies.len()];
    let mut parts = Vec::new();
    for geom in &info.geoms {
        let body = &info.bodies[geom.body];
        if !body.movable || !geom.visible || body.mass <= 0.0 {
            continue;
        }
        if let Some(solid) = Solid::new(geom) {
            volumes[geom.body] += solid.volume;
            parts.push(Part {
                body: geom.body,
                offset: geom.offset.map(f64::from).into(),
                rotation: rotation(geom.rotation),
                solid,
                mass: body.mass,
            });
        }
    }
    // El tope de impulso es del cuerpo entero, aunque tenga varias formas.
    for part in &mut parts {
        part.mass *= part.solid.volume / volumes[part.body];
    }
    parts
}

impl Water {
    fn apply(&self, part: &Part, ctx: &LayerContext, world: usize, wrench: &mut [f32; 6]) {
        let bodies = ctx.bodies;
        let i = world * bodies.bodies + part.body;
        let mass = part.mass * f64::from(bodies.mass[world]);
        let frame = rotation(bodies.rotation[i]);
        let arm = frame * part.offset;
        let orientation = frame * part.rotation;
        let up = orientation.conjugate() * DVec3::Z;
        let depth = self.level - f64::from(bodies.com[i][2]) - arm.z;
        let (fraction, center) = part.solid.submerged(up, depth);
        if fraction == 0.0 {
            return;
        }

        // El exceso de empuje sobre el peso no puede mover una pieza en reposo
        // más de un cuarto de su espesor medio (volumen / área) en un tick.
        let area = part.solid.area(up);
        let displaced = self.density * part.solid.volume * fraction;
        let max_accel = self.gravity + part.solid.volume / (4.0 * area * ctx.dt * ctx.dt);
        let lift = (self.gravity * displaced).min(mass * max_accel);
        let buoyancy = DVec3::Z * lift;
        let mut force = buoyancy;
        // El empuje actúa en el centro del volumen mojado, y puede hacer girar la forma.
        let mut turn = (orientation * center).cross(buoyancy);

        if self.drag > 0.0 {
            let linear = DVec3::from(bodies.linear[i].map(f64::from));
            let angular = DVec3::from(bodies.angular[i].map(f64::from));
            // Velocidad relativa predicha después del peso y del empuje.
            let relative = self.current - linear - angular.cross(arm);
            let predicted = relative - DVec3::Z * ((lift / mass - self.gravity) * ctx.dt);
            let direction = orientation.conjugate() * predicted.normalize_or_zero();
            let cross = part.solid.area(direction);
            let k = 0.5 * self.density * self.drag * cross * fraction;
            // Arrastre implícito: u + k·dt/m·u² = velocidad predicha.
            // La raíz positiva nunca invierte el movimiento relativo.
            let ratio = 1.0 / (0.5 + (0.25 + k * ctx.dt * predicted.length() / mass).sqrt());
            let mut after = predicted * ratio;
            if fraction < 1.0 {
                // El empuje se comporta como un resorte vertical. Acotamos su
                // rigidez con el área proyectada y usamos amortiguación crítica
                // para la pieza más el agua que sostiene su peso. Ambas
                // correcciones se anulan al salir del agua.
                let supported = displaced.min(mass);
                let stiffness = self.density * self.gravity * area * (supported / mass);
                let damping = 2.0 * (stiffness * (mass + supported)).sqrt();
                after.z /= 1.0 + ctx.dt * (damping + ctx.dt * stiffness) / mass;
            }
            force += (predicted - after) * (mass / ctx.dt);

            // Lo de arriba no ve el giro de la forma sobre su propio centro. Se frena igual,
            // con la inercia en lugar de la masa. Sin esto, lo que flota se balancea siempre.
            let inertia = part.solid.inertia * mass;
            let local = orientation.conjugate();
            let predicted = local * angular + local * turn * ctx.dt / inertia;
            let k = 0.5 * self.density * self.drag * fraction * part.solid.paddle;
            let slowed = 0.25 + k * (ctx.dt * predicted.length()) / inertia;
            let after = predicted / (0.5 + slowed.map(f64::sqrt));
            turn -= orientation * ((predicted - after) * inertia / ctx.dt);
        }
        let torque = arm.cross(force) + turn;
        for k in 0..3 {
            wrench[k] += force[k] as f32;
            wrench[k + 3] += torque[k] as f32;
        }
    }
}

impl Layer for Water {
    fn step(&mut self, ctx: &LayerContext, wrench: &mut WrenchBatch) -> anyhow::Result<()> {
        wrench.values.par_chunks_mut(wrench.bodies).with_min_len(64).enumerate().for_each(
            |(world, row)| {
                for part in &self.parts {
                    self.apply(part, ctx, world, &mut row[part.body]);
                }
            },
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::{Body, BodyBatch, Geom, Shape};

    fn geom(shape: Shape, size: [f32; 3]) -> Geom {
        Geom {
            body: 0,
            shape,
            size,
            visible: true,
            offset: [0.0; 3],
            rotation: [1.0, 0.0, 0.0, 0.0],
            color: [1.0; 4],
        }
    }

    #[test]
    fn drawing_surfaces_do_not_displace_their_bounding_boxes() {
        for shape in [Shape::Mesh(0), Shape::Terrain(0), Shape::Plane, Shape::Other] {
            assert!(Solid::new(&geom(shape, [1.0; 3])).is_none());
        }
    }

    #[test]
    fn spherical_cap_and_center_of_buoyancy() {
        let ball = Solid::new(&geom(Shape::Sphere, [1.0, 0.0, 0.0])).unwrap();
        let (wet, center) = ball.submerged(DVec3::Z, -0.5);
        assert!((wet - 5.0 / 32.0).abs() < 1e-12);
        assert!((center.z + 0.675).abs() < 1e-12);
        let (wet, center) = ball.submerged(DVec3::Z, 0.0);
        assert_eq!(wet, 0.5);
        assert_eq!(center, -0.375 * DVec3::Z);
    }

    #[test]
    fn tilted_solids_have_complementary_halves() {
        for shape in [Shape::Box, Shape::Ellipsoid, Shape::Cylinder, Shape::Capsule] {
            let solid = Solid::new(&geom(shape, [1.0, 2.0, 0.5])).unwrap();
            for up in [DVec3::X, -DVec3::Z, DVec3::new(1.0, -2.0, 3.0).normalize()] {
                assert_eq!(solid.submerged(up, -4.0), (0.0, DVec3::ZERO));
                assert_eq!(solid.submerged(up, 4.0), (1.0, DVec3::ZERO));
                let (half, center) = solid.submerged(up, 0.0);
                assert!((half - 0.5).abs() < 1e-9, "{shape:?}: {half}");
                assert!(center.dot(up) < 0.0);
                let (low, a) = solid.submerged(up, -0.25);
                let (high, b) = solid.submerged(-up, 0.25);
                assert!(low > 0.0 && low < half);
                assert!((low + high - 1.0).abs() < 1e-9);
                assert!((low * a + high * b).length() < 1e-9);
            }
        }
    }

    /// Una inercia uniforme, comparada con las fórmulas conocidas, y el agua que mueve cada giro.
    #[test]
    fn spinning_only_pushes_water_with_uneven_shapes() {
        let solid = |shape, size| Solid::new(&geom(shape, size)).unwrap();
        let ball = solid(Shape::Sphere, [0.5, 0.0, 0.0]);
        assert_eq!(ball.paddle, DVec3::ZERO);
        assert!((ball.inertia - DVec3::splat(0.1)).length() < 1e-12);
        // Una cápsula sin tramo recto es una esfera.
        let short = solid(Shape::Capsule, [0.5, 0.0, 0.0]);
        assert_eq!(short.paddle, DVec3::ZERO);
        assert!((short.inertia - ball.inertia).length() < 1e-12);
        for shape in [Shape::Cylinder, Shape::Capsule] {
            let rod = solid(shape, [0.1, 2.0, 0.0]);
            assert_eq!(rod.paddle.z, 0.0);
            assert!(rod.paddle.x > 1.6 && rod.paddle.x == rod.paddle.y);
        }
        // Un disco elíptico plano, como una paleta: ∫|y|³ dA.
        let blade = solid(Shape::Ellipsoid, [0.3, 0.5, 1e-9]);
        assert!((blade.paddle.x - 8.0 / 15.0 * 0.3 * 0.5f64.powi(4)).abs() < 1e-9);
        let plate = solid(Shape::Box, [0.3, 0.5, 1e-9]);
        assert!((plate.paddle.x - 0.3 * 0.5f64.powi(4)).abs() < 1e-9);
    }

    /// Bajo el agua, el giro baja como dicta el arrastre cuadrático: ω₀ / (1 + k ω₀ t / I).
    #[test]
    fn a_submerged_spin_decays_as_predicted() {
        let (half, mass, dt) = ([0.4, 0.2, 0.1], 64.0, 0.001);
        let info = RigidInfo {
            bodies: vec![Body { movable: true, mass, ..Default::default() }],
            geoms: vec![geom(Shape::Box, half)],
            worlds: 1,
            dt,
            ..Default::default()
        };
        let kind = water();
        let mut layer = kind.build(&kind.spec().defaults().unwrap(), &info).unwrap();
        let mut bodies = BodyBatch::new(1, 1);
        bodies.com[0][2] = -5.0;
        let [a, b, c] = half.map(f64::from);
        let k = 0.5 * 1000.0 * 0.47 * c * (a.powi(4) + b.powi(4));
        let inertia = mass / 3.0 * (a * a + b * b);
        let (start, mut spin) = (-6.0, -6.0);
        for tick in 0..2000 {
            bodies.angular[0] = [0.0, 0.0, spin as f32];
            let ctx = LayerContext { tick, dt, seed: 0, info: &info, bodies: &bodies };
            let mut wrench = WrenchBatch::new(1, 1);
            layer.step(&ctx, &mut wrench).unwrap();
            spin += f64::from(wrench.values[0][5]) * dt / inertia;
        }
        let expected = start / (1.0 + k * -start * 2.0 / inertia);
        assert!((spin / expected - 1.0).abs() < 0.002, "{spin} contra {expected}");
        assert!(spin.abs() < 0.8 * -start);
    }

    #[test]
    fn a_rotated_offset_adds_torque_only_in_wet_worlds() {
        let mut cube = geom(Shape::Box, [0.5; 3]);
        cube.offset = [1.0, 0.0, 0.0];
        let mut hidden = cube.clone();
        hidden.visible = false;
        let info = RigidInfo {
            bodies: vec![Body { movable: true, mass: 500.0, ..Default::default() }],
            geoms: vec![cube, hidden],
            worlds: 2,
            dt: 0.002,
            ..Default::default()
        };
        let mut bodies = BodyBatch::new(2, 1);
        // Un cuarto de vuelta alrededor de z: el centro de empuje queda en +y.
        let q = std::f32::consts::FRAC_1_SQRT_2;
        bodies.rotation[0] = [q, 0.0, 0.0, q];
        bodies.com[1][2] = 2.0;
        let ctx = LayerContext { tick: 0, dt: info.dt, seed: 0, info: &info, bodies: &bodies };
        let mut wrench = WrenchBatch::new(2, 1);
        wrench.values.fill([1.0; 6]);
        let kind = water();
        let mut layer = kind.build(&kind.spec().defaults().unwrap(), &info).unwrap();
        layer.step(&ctx, &mut wrench).unwrap();
        // La mitad de 1 m³ desplaza 500 kg y actúa a un metro del centro.
        assert_eq!(wrench.values[0], [1.0, 1.0, 4906.0, 4906.0, 1.0, 1.0]);
        assert_eq!(wrench.values[1], [1.0; 6]);
    }
}
