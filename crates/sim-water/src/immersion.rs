//! Recorte por el plano del agua en los ejes locales de cada forma.

use std::f64::consts::PI;

use glam::{DVec3, Vec3Swizzles};
use sim_core::{Geom, Shape};

pub(super) struct Solid {
    pub volume: f64,
    shape: Shape,
    size: DVec3,
    /// Áreas proyectadas sobre los planos perpendiculares a cada eje.
    areas: DVec3,
    /// Inercia por kilogramo al girar sobre cada eje, con la masa repartida por igual.
    pub inertia: DVec3,
    /// Cuánta agua empuja al girar sobre cada eje, en m⁵: la integral de la distancia al cubo
    /// sobre el área que avanza. Es cero donde el giro no mueve agua, como en una esfera.
    pub paddle: DVec3,
}

/// Suma, para cada eje, los valores de los otros dos.
fn others(v: DVec3) -> DVec3 {
    DVec3::splat(v.element_sum()) - v
}

impl Solid {
    pub fn new(geom: &Geom) -> Option<Self> {
        let [a, b, c] = geom.size.map(f64::from);
        let (size, areas, volume, inertia, paddle) = match geom.shape {
            Shape::Sphere | Shape::Ellipsoid => {
                let size =
                    if geom.shape == Shape::Sphere { DVec3::splat(a) } else { DVec3::new(a, b, c) };
                let volume = 4.0 * PI / 3.0 * size.element_product();
                let squares = size * size;
                // Exacto para un disco plano, y nulo si las dos mitades son iguales.
                let uneven = squares.yzx() - squares.zxy();
                let paddle = 8.0 / 15.0 * size * uneven * uneven;
                (size, 0.75 * volume / size, volume, others(squares) / 5.0, paddle)
            }
            Shape::Box => {
                let size = DVec3::new(a, b, c);
                let volume = 8.0 * size.element_product();
                let squares = size * size;
                let paddle = size * others(squares * squares);
                (size, 0.5 * volume / size, volume, others(squares) / 3.0, paddle)
            }
            Shape::Capsule | Shape::Cylinder => {
                let end = if geom.shape == Shape::Capsule { a } else { 0.0 };
                let disk = PI * a * a;
                let side = 4.0 * a * b + PI * end * end;
                let volume = disk * (2.0 * b + 4.0 * end / 3.0);
                // Los extremos son dos semiesferas o dos tapas planas.
                let ends = disk * 4.0 * end / 3.0 / volume;
                let across = (1.0 - ends) * (a * a / 4.0 + b * b / 3.0)
                    + ends * (0.4 * a * a + b * b + 0.75 * a * b);
                let along = (1.0 - ends) * a * a / 2.0 + ends * 0.4 * a * a;
                let tips = if geom.shape == Shape::Capsule {
                    disk * b.powi(3)
                } else {
                    8.0 / 15.0 * a.powi(5)
                };
                let paddle = a * b.powi(4) + tips;
                (
                    DVec3::new(a, a, b),
                    DVec3::new(side, side, disk),
                    volume,
                    DVec3::new(across, across, along),
                    DVec3::new(paddle, paddle, 0.0),
                )
            }
            Shape::Plane | Shape::Mesh(_) | Shape::Terrain(_) | Shape::Other => return None,
        };
        (volume > 0.0).then_some(Self { volume, shape: geom.shape, size, areas, inertia, paddle })
    }

    pub fn area(&self, direction: DVec3) -> f64 {
        match self.shape {
            Shape::Box => self.areas.dot(direction.abs()),
            Shape::Cylinder => {
                self.areas.x * direction.truncate().length() + self.areas.z * direction.z.abs()
            }
            Shape::Capsule => {
                self.areas.z + (self.areas.x - self.areas.z) * direction.truncate().length()
            }
            _ => (self.areas * direction).length(),
        }
    }

    /// Fracción de volumen y centro de la parte sumergida respecto del centro de la forma.
    /// El agua ocupa los puntos p con up·p <= depth.
    pub fn submerged(&self, up: DVec3, depth: f64) -> (f64, DVec3) {
        let height = match self.shape {
            Shape::Box => self.size.dot(up.abs()),
            Shape::Cylinder => self.size.z * up.z.abs() + self.size.x * up.truncate().length(),
            Shape::Capsule => self.size.z * up.z.abs() + self.size.x,
            _ => (self.size * up).length(),
        };
        if depth <= -height {
            return (0.0, DVec3::ZERO);
        }
        if depth >= height {
            return (1.0, DVec3::ZERO);
        }
        match self.shape {
            Shape::Box => cut_box(self.size, up, depth),
            Shape::Cylinder | Shape::Capsule => self.cut_disks(up, depth),
            _ => {
                // Al escalar el elipsoide a la esfera unidad queda un casquete de altura h.
                let h = 1.0 + depth / height;
                let fraction = h * h * (3.0 - h) / 4.0;
                let distance = 0.75 * (2.0 - h).powi(2) / (3.0 - h);
                (fraction, -self.size * self.size * up * (distance / height))
            }
        }
    }

    /// Integra discos perpendiculares al eje local z. Separa los extremos redondos
    /// y los cambios entre discos completos, cortados y secos.
    fn cut_disks(&self, up: DVec3, depth: f64) -> (f64, DVec3) {
        let (r, half) = (self.size.x, self.size.z);
        let end = if self.shape == Shape::Capsule { r } else { 0.0 };
        let radial = up.truncate().length();
        let outward = up.with_z(0.0).normalize_or_zero();
        let mut volume = 0.0;
        let mut moment = DVec3::ZERO;
        // Integramos desde el extremo más bajo hacia el más alto.
        let z = up.z.abs();
        let edge = |d: f64| if z == 0.0 { d.signum() * (half + end) } else { d / z };
        let wet = edge(depth - r * radial);
        let dry = edge(depth + r * radial);
        for (lo, hi) in [(-half - end, -half), (-half, half), (half, half + end)] {
            let split = wet.clamp(lo, hi);
            for (a, b) in [(lo, split), (split, dry.clamp(lo, hi))] {
                if b <= a {
                    continue;
                }
                // Gauss-Legendre de cuatro puntos por intervalo.
                for (node, weight) in [
                    (-0.8611363116, 0.3478548451),
                    (-0.3399810436, 0.6521451549),
                    (0.3399810436, 0.6521451549),
                    (0.8611363116, 0.3478548451),
                ] {
                    let t = (a + b + (b - a) * node) * 0.5;
                    let dz = weight * (b - a) * 0.5;
                    let radius = (r * r - (t.abs() - half).max(0.0).powi(2)).max(0.0).sqrt();
                    let distance = depth - z * t;
                    let (area, first) = if distance >= radius * radial {
                        (PI * radius * radius, 0.0)
                    } else if distance <= -radius * radial {
                        continue;
                    } else {
                        // Segmento circular del lado x <= corte.
                        let cut = distance / radial;
                        let chord = (radius * radius - cut * cut).max(0.0).sqrt();
                        (
                            radius * radius * (-cut / radius).clamp(-1.0, 1.0).acos() + cut * chord,
                            -2.0 / 3.0 * chord.powi(3),
                        )
                    };
                    volume += area * dz;
                    moment += (outward * first + DVec3::Z * (area * t * up.z.signum())) * dz;
                }
            }
        }
        if volume == 0.0 {
            return (0.0, DVec3::ZERO);
        }
        ((volume / self.volume).min(1.0), moment / volume)
    }
}

/// Divide la cara más expuesta al agua en columnas. El corte en cada columna
/// es continuo y exacto. Solo se aproxima la integración sobre esa cara.
fn cut_box(size: DVec3, up: DVec3, depth: f64) -> (f64, DVec3) {
    let extent = up * size;
    let k = extent.abs().max_position();
    let mut length = 0.0;
    let mut moment = DVec3::ZERO;
    const N: usize = 8;
    let middle = |i: usize| (2 * i + 1) as f64 / N as f64 - 1.0;
    for i in 0..N {
        for j in 0..N {
            let mut point = DVec3::ZERO;
            point[(k + 1) % 3] = middle(i);
            point[(k + 2) % 3] = middle(j);
            let wet = (1.0 + (depth - extent.dot(point)) / extent[k].abs()).clamp(0.0, 2.0);
            point[k] = (wet * 0.5 - 1.0) * extent[k].signum();
            length += wet;
            moment += wet * point;
        }
    }
    if length == 0.0 {
        return (0.0, DVec3::ZERO);
    }
    (length / (2 * N * N) as f64, size * moment / length)
}
