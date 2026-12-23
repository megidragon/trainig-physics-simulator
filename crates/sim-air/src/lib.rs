//! Capa de atmósfera. Viento constante o variable con arrastre cuadrático.
//!
//! Sobre cada forma actúa `F = ½·ρ·Cd·A·|v|·v`, donde `v` es la velocidad del aire respecto
//! de esa forma y `A` el área que ofrece en esa dirección. Se aplica en el centro de la
//! forma, así que también produce torque.
//!
//! No distingue si una parte está a resguardo de otra, ni modela sustentación.

use std::f32::consts::PI;

mod weather;
use glam::{Quat, Vec3};
use rayon::prelude::*;
use sim_core::{
    Geom, Kind, Layer, LayerContext, Param, ParamKind, RigidInfo, Shape, Spec, WrenchBatch,
};
use weather::Weather;

/// La capa de viento, como pieza elegible en un experimento.
pub fn wind() -> Kind<dyn Layer> {
    let spec = Spec {
        id: "viento".into(),
        name: "Viento".into(),
        help: "Aire que empuja y frena a los cuerpos".into(),
        params: vec![
            Param::new("velocidad", "Velocidad", ParamKind::Vector { len: 3 })
                .default([0.0; 3])
                .unit("m/s")
                .help("Hacia dónde sopla. En cero, el aire igual frena"),
            Param::new("densidad", "Densidad", ParamKind::POSITIVE)
                .default(1.204)
                .unit("kg/m³")
                .help("La del aire a nivel del mar es 1,204"),
            Param::new("arrastre", "Arrastre", ParamKind::POSITIVE)
                .default(0.47)
                .help("El de una esfera lisa es 0,47"),
            Param::new("exponente", "Exponente", ParamKind::FRACTION)
                .default(0.)
                .help("Cero mantiene el viento uniforme"),
            Param::new("altura", "Altura de referencia", ParamKind::POSITIVE)
                .default(10.)
                .unit("m"),
            Param::new("turbulencia", "Turbulencia", ParamKind::POSITIVE)
                .default(0.)
                .unit("m/s")
                .help("Desviación típica longitudinal"),
            Param::new("escala", "Escala", ParamKind::POSITIVE).default(10.).unit("m"),
            Param::new("rafaga", "Ráfaga", ParamKind::POSITIVE)
                .default(0.)
                .unit("m/s")
                .help("Aumento máximo de velocidad"),
            Param::new("frecuencia", "Frecuencia", ParamKind::POSITIVE).default(0.2).unit("1/s"),
            Param::new("duracion", "Duración", ParamKind::POSITIVE).default(1.).unit("s"),
        ],
    };
    Kind::new(spec, |params, info| -> anyhow::Result<Box<dyn Layer>> {
        let config = WindConfig {
            velocity: params.vector("velocidad").map(|v: f64| v as f32),
            density: params.number("densidad") as f32,
            drag: params.number("arrastre") as f32,
        };
        let mut wind = Wind::new(config, info);
        wind.weather = Weather::new(params, config.velocity.into(), info.dt, info.worlds)?;
        Ok(Box::new(wind))
    })
    .expect("la descripción incluida es válida")
}

/// Características del aire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindConfig {
    /// Velocidad del aire en m/s. En cero, el aire quieto igual frena a los cuerpos.
    pub velocity: [f32; 3],
    /// Densidad en kg/m³. A nivel del mar y 20 °C, 1,204.
    pub density: f32,
    /// Coeficiente de arrastre. El de una esfera lisa es 0,47.
    pub drag: f32,
}

/// Aplica el arrastre del aire sobre cada geometría de los cuerpos móviles.
pub struct Wind {
    config: WindConfig,
    surfaces: Vec<Surface>,
    weather: Weather,
}

struct Surface {
    body: usize,
    offset: Vec3,
    rotation: Quat,
    /// Área proyectada según cada eje propio.
    area: Vec3,
    /// Tope de `F / v`, para que el arrastre nunca invierta la velocidad en un paso.
    limit: f32,
}

impl Wind {
    /// Prepara las superficies expuestas de los cuerpos móviles de `info`.
    pub fn new(config: WindConfig, info: &RigidInfo) -> Self {
        let exposed = |g: &&Geom| {
            g.visible && info.bodies[g.body].movable && projected_area(g).max_element() > 0.0
        };
        let mut per_body = vec![0u32; info.bodies.len()];
        for geom in info.geoms.iter().filter(exposed) {
            per_body[geom.body] += 1;
        }
        let surfaces = info
            .geoms
            .iter()
            .filter(exposed)
            .map(|g| {
                let [w, x, y, z] = g.rotation;
                let share = info.bodies[g.body].mass as f32 / per_body[g.body] as f32;
                Surface {
                    body: g.body,
                    offset: g.offset.into(),
                    rotation: Quat::from_xyzw(x, y, z, w),
                    area: projected_area(g),
                    limit: share / info.dt as f32,
                }
            })
            .collect();
        Self { config, surfaces, weather: Weather::default() }
    }
}

impl Layer for Wind {
    fn reset(&mut self) {
        self.weather.reset();
    }
    fn restart(&mut self, world: usize) {
        self.weather.restart(world);
    }
    fn save(&self) -> Vec<u8> {
        self.weather.save()
    }
    fn restore(&mut self, data: &[u8]) -> anyhow::Result<()> {
        self.weather.restore(data)
    }

    fn step(&mut self, ctx: &LayerContext, wrench: &mut WrenchBatch) -> anyhow::Result<()> {
        self.weather.advance(ctx);
        let weather = &self.weather;
        let bodies = ctx.bodies;
        let wind = Vec3::from(self.config.velocity);
        let pressure = 0.5 * self.config.density * self.config.drag;
        let surfaces = &self.surfaces;
        wrench.values.par_chunks_mut(wrench.bodies).with_min_len(64).enumerate().for_each(
            |(world, row)| {
                let extra = weather.disturbance(world);
                let heavier = bodies.mass[world];
                for s in surfaces {
                    let i = world * bodies.bodies + s.body;
                    let [w, x, y, z] = bodies.rotation[i];
                    let rotation = Quat::from_xyzw(x, y, z, w);
                    let arm = rotation * s.offset;
                    let own =
                        Vec3::from(bodies.linear[i]) + Vec3::from(bodies.angular[i]).cross(arm);
                    let relative = weather.velocity(wind, bodies.com[i][2] + arm.z, extra) - own;
                    let speed = relative.length();
                    if speed < 1e-6 {
                        continue;
                    }
                    let direction = (rotation * s.rotation).conjugate() * (relative / speed);
                    let area = (s.area * direction).length();
                    let force = relative * (pressure * area * speed).min(s.limit * heavier);
                    let torque = arm.cross(force);
                    for k in 0..3 {
                        row[s.body][k] += force[k];
                        row[s.body][k + 3] += torque[k];
                    }
                }
            },
        );
        Ok(())
    }
}

/// Área que cada forma ofrece mirada a lo largo de sus tres ejes.
///
/// Entre ejes se interpola como en un elipsoide, para el que la fórmula es exacta.
fn projected_area(geom: &Geom) -> Vec3 {
    let [a, b, c] = geom.size;
    match geom.shape {
        Shape::Sphere => Vec3::splat(PI * a * a),
        Shape::Ellipsoid => PI * Vec3::new(b * c, a * c, a * b),
        Shape::Box => 4.0 * Vec3::new(b * c, a * c, a * b),
        Shape::Cylinder => Vec3::new(4.0 * a * b, 4.0 * a * b, PI * a * a),
        Shape::Capsule => {
            let side = 4.0 * a * b + PI * a * a;
            Vec3::new(side, side, PI * a * a)
        }
        Shape::Plane | Shape::Mesh(_) | Shape::Terrain(_) | Shape::Other => Vec3::ZERO,
    }
}
