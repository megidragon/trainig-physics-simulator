//! División de la superficie de los cuerpos en placas.

use std::f32::consts::PI;

use glam::{Mat3, Quat, Vec3};
use sim_core::{Geom, Shape};

/// Un trozo casi plano de superficie, en el marco de su cuerpo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plate {
    /// Centro, respecto del centro de masa.
    pub center: Vec3,
    /// Hacia afuera, de largo uno.
    pub normal: Vec3,
    /// En m².
    pub area: f32,
    /// Radio del disco de la misma área.
    pub radius: f32,
}

impl Plate {
    /// Área por profundidad, en m³: lo que multiplica a la ley. `depth` es la del centro y
    /// `tilt` la componente vertical de la normal, ya girada.
    ///
    /// Una placa que asoma cuenta solo por la parte hundida. Así la fuerza crece de a poco al
    /// entrar, en vez de a saltos.
    pub fn column(&self, depth: f32, tilt: f32) -> f32 {
        let span = self.radius * (1.0 - tilt * tilt).max(0.0).sqrt();
        if depth >= span {
            self.area * depth
        } else if depth > -span {
            self.area * (depth + span).powi(2) / (4.0 * span)
        } else {
            0.0
        }
    }
}

/// Divisiones del lado más largo de cada cara.
const TILES: usize = 4;

/// Las placas de una forma con `tiles` divisiones por lado. Vacío si no se sabe dividir.
pub fn plates(geom: &Geom, tiles: usize) -> Vec<Plate> {
    let [a, b, c] = geom.size;
    let mut out = Vec::new();
    match geom.shape {
        Shape::Sphere => ellipsoid(Vec3::splat(a), tiles, &mut out),
        Shape::Ellipsoid => ellipsoid(Vec3::new(a, b, c), tiles, &mut out),
        Shape::Box => cuboid(Vec3::new(a, b, c), tiles, &mut out),
        Shape::Cylinder => {
            tube(a, b, tiles, &mut out);
            for side in [-1.0, 1.0] {
                disc(a, side * b, tiles, &mut out);
            }
        }
        Shape::Capsule => {
            tube(a, b, tiles, &mut out);
            let start = out.len();
            ellipsoid(Vec3::splat(a), tiles, &mut out);
            for plate in &mut out[start..] {
                plate.center.z += b.copysign(plate.normal.z);
            }
        }
        Shape::Plane | Shape::Mesh(_) | Shape::Terrain(_) | Shape::Other => {}
    }
    let rotation = turn(geom);
    for plate in &mut out {
        plate.center = rotation * plate.center + Vec3::from(geom.offset);
        plate.normal = rotation * plate.normal;
    }
    out
}

/// Las placas de una forma, con la división que usa la capa.
pub fn default_plates(geom: &Geom) -> Vec<Plate> {
    plates(geom, TILES)
}

/// Volumen de una forma e inercia respecto de su centro por unidad de masa, en los ejes del
/// cuerpo.
pub fn solid(geom: &Geom) -> (f32, Mat3) {
    let [a, b, c] = geom.size;
    let (volume, spread) = match geom.shape {
        Shape::Sphere => (4.0 / 3.0 * PI * a * a * a, Vec3::splat(a * a / 5.0)),
        Shape::Ellipsoid => (4.0 / 3.0 * PI * a * b * c, Vec3::new(a * a, b * b, c * c) / 5.0),
        Shape::Box => (8.0 * a * b * c, Vec3::new(a * a, b * b, c * c) / 3.0),
        Shape::Cylinder => (2.0 * PI * a * a * b, Vec3::new(a * a / 4.0, a * a / 4.0, b * b / 3.0)),
        // Como el cilindro del mismo volumen.
        Shape::Capsule => {
            let half = b + 2.0 / 3.0 * a;
            (2.0 * PI * a * a * half, Vec3::new(a * a / 4.0, a * a / 4.0, half * half / 3.0))
        }
        Shape::Plane | Shape::Mesh(_) | Shape::Terrain(_) | Shape::Other => (0.0, Vec3::ZERO),
    };
    let own = Mat3::from_diagonal(Vec3::splat(spread.element_sum()) - spread);
    let rotation = Mat3::from_quat(turn(geom));
    (volume, rotation * own * rotation.transpose())
}

fn turn(geom: &Geom) -> Quat {
    let [w, x, y, z] = geom.rotation;
    Quat::from_xyzw(x, y, z, w)
}

fn plate(center: Vec3, normal: Vec3, area: f32) -> Plate {
    Plate { center, normal, area, radius: (area / PI).sqrt() }
}

/// Centros de `n` tramos iguales entre −1 y 1.
fn middles(n: usize) -> impl Iterator<Item = f32> + Clone {
    (0..n).map(move |i| (2 * i + 1) as f32 / n as f32 - 1.0)
}

/// Tramos para un lado, de modo que las placas salgan parecidas entre sí.
fn split(side: f32, longest: f32, tiles: usize) -> usize {
    ((side / longest * tiles as f32).ceil() as usize).max(3)
}

/// Proyecta sobre la superficie las celdas de un cubo. Así queda igual en los tres ejes, y un
/// cuerpo simétrico recibe fuerzas simétricas.
fn ellipsoid(axes: Vec3, tiles: usize, out: &mut Vec<Plate>) {
    let volume = axes.element_product();
    let start = out.len();
    let mut total = 0.0;
    for (axis, side) in faces() {
        for u in middles(tiles) {
            for v in middles(tiles) {
                // La tangente reparte mejor las celdas que una división pareja.
                let (u, v) = ((u * PI / 4.0).tan(), (v * PI / 4.0).tan());
                let cube = place(axis, side, u, v);
                let on_sphere = cube.normalize();
                // Ángulo sólido de la celda, sin una constante que se corrige al final.
                let share = (1.0 + u * u) * (1.0 + v * v) / cube.length().powi(3);
                total += share;
                let stretched = on_sphere / axes;
                out.push(plate(
                    on_sphere * axes,
                    stretched.normalize(),
                    volume * stretched.length() * share,
                ));
            }
        }
    }
    for p in &mut out[start..] {
        *p = plate(p.center, p.normal, p.area * 4.0 * PI / total);
    }
}

fn cuboid(half: Vec3, tiles: usize, out: &mut Vec<Plate>) {
    let longest = half.max_element();
    for (axis, side) in faces() {
        let (a, b) = (half[(axis + 1) % 3], half[(axis + 2) % 3]);
        let (n, m) = (split(a, longest, tiles), split(b, longest, tiles));
        for u in middles(n) {
            for v in middles(m) {
                let area = 4.0 * a * b / (n * m) as f32;
                out.push(plate(place(axis, side, u, v) * half, place(axis, side, 0.0, 0.0), area));
            }
        }
    }
}

/// El costado de un cilindro a lo largo de z.
fn tube(radius: f32, half: f32, tiles: usize, out: &mut Vec<Plate>) {
    let around = 4 * tiles;
    let along = split(half, half.max(radius), tiles);
    let area = 4.0 * PI * radius * half / (around * along) as f32;
    for i in 0..around {
        let (sin, cos) = ((i as f32 + 0.5) * 2.0 * PI / around as f32).sin_cos();
        let normal = Vec3::new(cos, sin, 0.0);
        for z in middles(along) {
            out.push(plate(normal * radius + Vec3::Z * z * half, normal, area));
        }
    }
}

/// Una tapa, a la altura `z` y mirando hacia ese lado.
fn disc(radius: f32, z: f32, tiles: usize, out: &mut Vec<Plate>) {
    let rings = tiles.div_ceil(2);
    let around = 2 * tiles;
    for ring in 0..rings {
        let (inner, outer) = (ring as f32 / rings as f32, (ring + 1) as f32 / rings as f32);
        let middle = ((inner * inner + outer * outer) / 2.0).sqrt() * radius;
        let area = PI * radius * radius * (outer * outer - inner * inner) / around as f32;
        for i in 0..around {
            let (sin, cos) = ((i as f32 + 0.5) * 2.0 * PI / around as f32).sin_cos();
            let center = Vec3::new(middle * cos, middle * sin, z);
            out.push(plate(center, Vec3::Z * z.signum(), area));
        }
    }
}

fn faces() -> impl Iterator<Item = (usize, f32)> {
    (0..3).flat_map(|axis| [(axis, -1.0), (axis, 1.0)])
}

fn place(axis: usize, side: f32, u: f32, v: f32) -> Vec3 {
    let mut p = Vec3::ZERO;
    p[axis] = side;
    p[(axis + 1) % 3] = u;
    p[(axis + 2) % 3] = v;
    p
}
