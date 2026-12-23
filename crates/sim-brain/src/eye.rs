//! La vista: lo que un ojo tiene delante, en grises.
//!
//! Se calcula en la CPU, rayo por rayo, con las mismas formas que chocan. No depende de la
//! tarjeta gráfica ni del visor, así que un cerebro ve lo mismo con ventana y sin ella.

use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sim_core::{Geom, RigidInfo, Shape};

use crate::nerves::Slot;

type Vector = [f32; 3];
type Matrix = [Vector; 3];

/// Rayos por lado de cada punto de la imagen. Sin esto, lo pequeño parpadea al moverse.
const SAMPLES: usize = 2;
/// La luz viene de arriba y un poco de costado, como en el visor.
const TO_SUN: Vector = [-0.421, -0.361, 0.832];
/// Claridad del fondo, donde no hay nada.
const SKY: f32 = 0.85;
/// Lado de los cuadros del suelo: sin ellos no se notaría que uno avanza.
const TILE: f32 = 0.5;
/// Entre estas distancias el suelo se confunde con el horizonte.
const HAZE: [f32; 2] = [15.0, 60.0];

#[derive(Debug)]
pub struct Eye {
    /// Posición y rotación del ojo.
    place: [Slot; 2],
    /// Las de cada cuerpo que puede ver.
    bodies: Vec<[Slot; 2]>,
    parts: Vec<Part>,
    /// Hacia dónde mira cada rayo, en el marco del ojo. Por filas, desde arriba a la izquierda.
    rays: Vec<Vector>,
    /// Ancho y alto de la imagen.
    size: [usize; 2],
}

/// Una forma visible.
#[derive(Debug)]
struct Part {
    /// Su lugar en [`Eye::bodies`]. Sin él, es parte del entorno fijo.
    body: Option<usize>,
    shape: Shape,
    size: Vector,
    offset: Vector,
    rotation: Matrix,
    /// Claridad de su color.
    tone: f32,
    /// Radio de la esfera que la contiene. Infinito en un plano.
    reach: f32,
}

/// Una forma, vista desde el ojo en un instante.
struct Seen<'a> {
    part: &'a Part,
    /// Ejes de la forma, en el mundo.
    axes: Matrix,
    /// El ojo, en el marco de la forma.
    origin: Vector,
    /// Hacia su centro, y el coseno del ángulo que ocupa alrededor.
    toward: Vector,
    cosine: f32,
}

impl Eye {
    /// Lee `{ ojo = "cuerpo", campo = [ancho, alto], pixeles = [ancho, alto], no_ve = […] }`.
    pub fn parse(
        table: &toml::Table,
        info: &RigidInfo,
        slot: &mut impl FnMut(&str) -> Result<Slot>,
    ) -> Result<Self> {
        for key in table.keys() {
            ensure!(
                ["ojo", "campo", "pixeles", "no_ve"].contains(&key.as_str()),
                "{key} no existe. Un ojo admite: ojo, campo, pixeles, no_ve"
            );
        }
        let pair = |key: &str| -> Result<[f64; 2]> {
            let list = table.get(key).and_then(toml::Value::as_array);
            let numbers = list.map(|list| {
                let number = |v: &toml::Value| v.as_float().or(v.as_integer().map(|n| n as f64));
                list.iter().filter_map(number).collect::<Vec<_>>()
            });
            numbers
                .and_then(|numbers| numbers.try_into().ok())
                .with_context(|| format!("{key} debe ser una lista de 2 números"))
        };
        let field = pair("campo")?;
        ensure!(
            (1.0..=360.0).contains(&field[0]) && (1.0..=180.0).contains(&field[1]),
            "campo va en grados: hasta 360 de ancho y 180 de alto"
        );
        let pixels = pair("pixeles")?;
        ensure!(
            pixels.iter().all(|n| (1.0..=1024.0).contains(n) && n.fract() == 0.0),
            "pixeles debe tener dos números enteros, de 1 a 1024"
        );
        let size = pixels.map(|n| n as usize);
        let names = match table.get("no_ve") {
            None => Vec::new(),
            Some(list) => list
                .as_array()
                .and_then(|list| list.iter().map(toml::Value::as_str).collect::<Option<Vec<_>>>())
                .context("no_ve debe ser una lista de cuerpos")?,
        };
        let mut hidden = Vec::new();
        for name in names {
            let body = info.bodies.iter().position(|body| body.name == name);
            hidden.push(body.with_context(|| format!("no_ve: no hay ningún cuerpo «{name}»"))?);
        }
        let name = table["ojo"].as_str().context("ojo debe ser el nombre de un cuerpo")?;
        let mut place = |name: &str| -> Result<[Slot; 2]> {
            Ok([
                slot(&format!("cuerpo/{name}/posicion"))?,
                slot(&format!("cuerpo/{name}/rotacion"))?,
            ])
        };

        let eye = place(name)?;
        let (mut bodies, mut places) = (Vec::new(), vec![None; info.bodies.len()]);
        let mut parts = Vec::new();
        for geom in &info.geoms {
            let known = !matches!(geom.shape, Shape::Terrain(_) | Shape::Other);
            if !geom.visible || !known || hidden.contains(&geom.body) {
                continue;
            }
            // El primer cuerpo es el entorno fijo, y no tiene canales.
            if geom.body > 0 && places[geom.body].is_none() {
                bodies.push(place(&info.bodies[geom.body].name)?);
                places[geom.body] = Some(bodies.len() - 1);
            }
            parts.push(Part::new(geom, places[geom.body]));
        }
        Ok(Self { place: eye, bodies, parts, rays: rays(field.map(f64::to_radians), size), size })
    }

    /// La imagen, como la espera human-brain-little.
    pub fn look(&self, inputs: &[f32]) -> Value {
        let [width, height] = self.size;
        json!({ "b64": base64(&self.draw(inputs)), "forma": [height, width], "tipo": "u8" })
    }

    fn draw(&self, inputs: &[f32]) -> Vec<u8> {
        let pose = |[position, rotation]: &[Slot; 2]| {
            let p = &inputs[position.first..][..3];
            let q = &inputs[rotation.first..][..4];
            ([p[0], p[1], p[2]], matrix([q[0], q[1], q[2], q[3]]))
        };
        let (eye, facing) = pose(&self.place);
        let poses: Vec<_> = self.bodies.iter().map(pose).collect();
        let still = ([0.0; 3], matrix([1.0, 0.0, 0.0, 0.0]));
        let seen: Vec<_> = self
            .parts
            .iter()
            .map(|part| part.seen_from(eye, part.body.map_or(still, |body| poses[body])))
            .collect();

        let per_pixel = SAMPLES * SAMPLES;
        let mut image = Vec::with_capacity(self.rays.len() / per_pixel);
        for rays in self.rays.chunks_exact(per_pixel) {
            let light: f32 = rays.iter().map(|ray| light(&seen, eye, rotate(&facing, *ray))).sum();
            image.push((light / per_pixel as f32 * 255.0).round().clamp(0.0, 255.0) as u8);
        }
        image
    }
}

/// Rayos de una imagen en la que cada punto abarca los mismos grados. El ojo mira hacia x.
fn rays(field: [f64; 2], [width, height]: [usize; 2]) -> Vec<Vector> {
    let mut rays = Vec::with_capacity(width * height * SAMPLES * SAMPLES);
    let step = |i: usize, sample: usize, count: usize| {
        (i as f64 + (sample as f64 + 0.5) / SAMPLES as f64) / count as f64 - 0.5
    };
    for row in 0..height {
        for column in 0..width {
            for sample in 0..SAMPLES * SAMPLES {
                let right = field[0] * step(column, sample % SAMPLES, width);
                let up = -field[1] * step(row, sample / SAMPLES, height);
                let (level, side) = (up.cos(), right.sin());
                rays.push([(level * right.cos()) as f32, (-level * side) as f32, up.sin() as f32]);
            }
        }
    }
    rays
}

/// Claridad de lo primero que encuentra un rayo.
fn light(seen: &[Seen], eye: Vector, ray: Vector) -> f32 {
    let mut nearest = f32::INFINITY;
    let mut hit = None;
    for thing in seen {
        // Casi todas las formas quedan fuera del rayo: se descartan con una cuenta.
        if dot(ray, thing.toward) < thing.cosine {
            continue;
        }
        let local = [0, 1, 2].map(|i| dot(ray, column(&thing.axes, i)));
        if let Some((distance, normal)) =
            meet(thing.part.shape, thing.part.size, thing.origin, local)
            && distance < nearest
        {
            nearest = distance;
            hit = Some((thing, normal));
        }
    }
    let Some((thing, normal)) = hit else { return SKY };
    let normal = rotate(&thing.axes, normal);
    let mut tone = thing.part.tone;
    if thing.part.shape == Shape::Plane {
        let spot = [0, 1].map(|i| ((eye[i] + ray[i] * nearest) / TILE).floor() as i64);
        // De lejos los cuadros ya no se distinguen.
        let contrast = 0.12 * (1.0 - nearest / 8.0).max(0.0);
        tone *= if (spot[0] + spot[1]) % 2 == 0 { 1.0 + contrast } else { 1.0 - contrast };
    }
    let sky = 0.5 + 0.5 * normal[2];
    let shaded = tone * (0.36 + 0.21 * sky + 0.5 * dot(normal, TO_SUN).max(0.0));
    let haze = ((nearest - HAZE[0]) / (HAZE[1] - HAZE[0])).clamp(0.0, 1.0);
    shaded + (SKY - shaded) * haze
}

impl Part {
    fn new(geom: &Geom, body: Option<usize>) -> Self {
        let [a, b, c] = geom.size;
        let reach = match geom.shape {
            Shape::Plane => f32::INFINITY,
            Shape::Sphere => a,
            Shape::Capsule => a + b,
            Shape::Cylinder => a.hypot(b),
            Shape::Ellipsoid => a.max(b).max(c),
            _ => dot(geom.size, geom.size).sqrt(),
        };
        let [red, green, blue, _] = geom.color;
        Self {
            body,
            shape: geom.shape,
            size: geom.size,
            offset: geom.offset,
            rotation: matrix(geom.rotation),
            tone: 0.299 * red + 0.587 * green + 0.114 * blue,
            reach,
        }
    }

    fn seen_from(&self, eye: Vector, (position, rotation): (Vector, Matrix)) -> Seen<'_> {
        let center = add(position, rotate(&rotation, self.offset));
        let axes = product(&rotation, &self.rotation);
        let gap = [0, 1, 2].map(|i| center[i] - eye[i]);
        let distance = dot(gap, gap).sqrt();
        let origin = [0, 1, 2].map(|i| -dot(gap, column(&axes, i)));
        // Desde dentro de su esfera puede estar en cualquier dirección.
        let sine = self.reach / distance;
        let cosine = if sine < 1.0 { (1.0 - sine * sine).sqrt() } else { -1.0 };
        let toward = if distance > 0.0 { gap.map(|v| v / distance) } else { [1.0, 0.0, 0.0] };
        Seen { part: self, axes, origin, toward, cosine: cosine - 1e-5 }
    }
}

/// Dónde entra un rayo en una forma centrada en el origen, y hacia dónde mira ahí su superficie.
/// Si el rayo nace dentro, no la ve.
fn meet(shape: Shape, size: Vector, from: Vector, ray: Vector) -> Option<(f32, Vector)> {
    let at = |t: f32| add(from, ray.map(|v| v * t));
    match shape {
        Shape::Plane => {
            let t = -from[2] / ray[2];
            (from[2] > 0.0 && t > 0.0).then_some((t, [0.0, 0.0, 1.0]))
        }
        Shape::Sphere => {
            let t = root(dot(ray, ray), dot(from, ray), dot(from, from) - size[0] * size[0])?;
            Some((t, at(t).map(|v| v / size[0])))
        }
        Shape::Ellipsoid => {
            let squeeze = |v: Vector| [0, 1, 2].map(|i| v[i] / size[i]);
            let (o, r) = (squeeze(from), squeeze(ray));
            let t = root(dot(r, r), dot(o, r), dot(o, o) - 1.0)?;
            Some((t, unit(squeeze(squeeze(at(t))))))
        }
        Shape::Capsule | Shape::Cylinder => {
            let [radius, half, _] = size;
            let flat = |a: Vector, b: Vector| a[0] * b[0] + a[1] * b[1];
            let side = root(flat(ray, ray), flat(from, ray), flat(from, from) - radius * radius);
            if let Some(t) = side
                && at(t)[2].abs() <= half
            {
                let p = at(t);
                return Some((t, [p[0] / radius, p[1] / radius, 0.0]));
            }
            // Entra por una punta: la del lado de donde viene.
            if shape == Shape::Cylinder {
                let end = half * from[2].signum();
                let t = (end - from[2]) / ray[2];
                let p = at(t);
                let inside = from[2].abs() > half && t > 0.0 && flat(p, p) <= radius * radius;
                return inside.then_some((t, [0.0, 0.0, end.signum()]));
            }
            let caps = [-half, half].map(|end| {
                let o = [from[0], from[1], from[2] - end];
                let t = root(dot(ray, ray), dot(o, ray), dot(o, o) - radius * radius)?;
                let p = add(o, ray.map(|v| v * t));
                Some((t, p.map(|v| v / radius)))
            });
            // Desde dentro se vería la otra punta.
            let axis = [0.0, 0.0, from[2].clamp(-half, half)];
            let gap = [0, 1, 2].map(|i| from[i] - axis[i]);
            if dot(gap, gap) < radius * radius {
                return None;
            }
            caps.into_iter().flatten().min_by(|a, b| a.0.total_cmp(&b.0))
        }
        // De una malla se conoce la caja que la contiene.
        Shape::Box | Shape::Mesh(_) => {
            let (mut enter, mut leave, mut face) = (f32::NEG_INFINITY, f32::INFINITY, 0);
            for i in 0..3 {
                let (a, b) = ((-size[i] - from[i]) / ray[i], (size[i] - from[i]) / ray[i]);
                let (near, far) = if a <= b { (a, b) } else { (b, a) };
                // Un rayo paralelo a la cara y dentro de ella da valores sin sentido: no limita.
                if near > enter {
                    (enter, face) = (near, i);
                }
                if far < leave {
                    leave = far;
                }
            }
            let mut normal = [0.0; 3];
            normal[face] = -ray[face].signum();
            (enter > 0.0 && enter <= leave).then_some((enter, normal))
        }
        Shape::Terrain(_) | Shape::Other => None,
    }
}

/// La primera solución de `a·t² + 2·b·t + c = 0`, si está delante y se empieza fuera.
fn root(a: f32, b: f32, c: f32) -> Option<f32> {
    let inside = b * b - a * c;
    (inside >= 0.0 && c > 0.0 && b < 0.0).then(|| (-b - inside.sqrt()) / a)
}

fn dot(a: Vector, b: Vector) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn add(a: Vector, b: Vector) -> Vector {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn unit(v: Vector) -> Vector {
    let length = dot(v, v).sqrt();
    v.map(|x| x / length)
}

fn column(m: &Matrix, i: usize) -> Vector {
    [m[0][i], m[1][i], m[2][i]]
}

fn rotate(m: &Matrix, v: Vector) -> Vector {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}

fn product(a: &Matrix, b: &Matrix) -> Matrix {
    a.map(|row| [0, 1, 2].map(|i| dot(row, column(b, i))))
}

/// Matriz de un cuaternión `(w, x, y, z)`.
fn matrix([w, x, y, z]: [f32; 4]) -> Matrix {
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y)],
        [2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x)],
        [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let group = chunk.iter().fold(0, |group, byte| group << 8 | *byte as u32)
            << (8 * (3 - chunk.len()));
        for i in 0..4 {
            let letter = LETTERS[(group >> (18 - 6 * i) & 63) as usize] as char;
            text.push(if i <= chunk.len() { letter } else { '=' });
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use sim_core::Body;

    use super::*;

    const WIDTH: usize = 41;

    fn geom(shape: Shape, body: usize, size: Vector, color: f32) -> Geom {
        Geom {
            shape,
            body,
            size,
            color: [color, color, color, 1.0],
            offset: [0.0; 3],
            rotation: [1.0, 0.0, 0.0, 0.0],
            visible: true,
        }
    }

    /// Un ojo a 1 m de altura que mira a +x, y una cosa en `place`.
    fn look(shape: Shape, size: Vector, place: Vector, turn: [f32; 4]) -> Vec<u8> {
        let body = |name: &str| Body { name: name.into(), ..Default::default() };
        let info = RigidInfo {
            worlds: 1,
            bodies: vec![body("mundo"), body("ojo"), body("cosa"), body("nariz")],
            geoms: vec![
                geom(shape, 2, size, 0.0),
                // Está justo delante, pero no se la ve.
                geom(Shape::Sphere, 3, [0.05; 3], 1.0),
            ],
            ..Default::default()
        };
        let table: toml::Table =
            toml::from_str("ojo = 'ojo'\ncampo = [82, 82]\npixeles = [41, 41]\nno_ve = ['nariz']")
                .unwrap();
        let mut inputs = Vec::new();
        let mut slot = |name: &str| {
            let first = inputs.len();
            match name {
                "cuerpo/ojo/posicion" => inputs.extend([0.0, 0.0, 1.0]),
                "cuerpo/cosa/posicion" => inputs.extend(place),
                "cuerpo/cosa/rotacion" => inputs.extend(turn),
                "cuerpo/nariz/posicion" => inputs.extend([0.1, 0.0, 1.0]),
                _ => inputs.extend([1.0, 0.0, 0.0, 0.0]),
            }
            Ok(Slot { first, len: inputs.len() - first })
        };
        let eye = Eye::parse(&table, &info, &mut slot).unwrap();
        eye.draw(&inputs)
    }

    /// Filas y columnas que ocupa lo oscuro: arriba, abajo, izquierda y derecha.
    fn dark(image: &[u8]) -> Option<[usize; 4]> {
        let spots = (0..image.len()).filter(|i| image[*i] < 100);
        spots.map(|i| (i / WIDTH, i % WIDTH)).fold(None, |edges, (row, column)| {
            let [top, bottom, left, right] = edges.unwrap_or([row, row, column, column]);
            Some([top.min(row), bottom.max(row), left.min(column), right.max(column)])
        })
    }

    const STRAIGHT: [f32; 4] = [1.0, 0.0, 0.0, 0.0];

    #[test]
    fn things_are_where_they_should_be() {
        // Cada punto abarca 2°. Una esfera de 10 cm a 1 m ocupa ±5,7°.
        let ball = |place| dark(&look(Shape::Sphere, [0.1; 3], place, STRAIGHT));
        assert_eq!(ball([1.0, 0.0, 1.0]), Some([18, 22, 18, 22]));
        // La izquierda del ojo es +y, y va a la izquierda de la imagen. Arriba va arriba.
        let [top, _, left, right] = ball([1.0, 0.5, 1.0]).unwrap();
        assert!(top > 15 && right < 12 && left > 0, "{left} a {right}");
        assert!(ball([1.0, 0.0, 1.5]).unwrap()[1] < 12);
        // Detrás no se ve nada.
        assert_eq!(ball([-1.0, 0.0, 1.0]), None);
    }

    #[test]
    fn every_shape_has_its_outline() {
        let edges = |shape, size, turn| dark(&look(shape, size, [1.0, 0.0, 1.0], turn));
        // Acostada hacia la izquierda: media vuelta de 90° alrededor de x.
        let lying = [0.5f32.sqrt(), 0.5f32.sqrt(), 0.0, 0.0];
        for shape in [Shape::Capsule, Shape::Cylinder] {
            let [top, bottom, left, right] = edges(shape, [0.05, 0.3, 0.0], STRAIGHT).unwrap();
            assert!(bottom - top > 14 && right - left < 5, "{shape:?} de pie");
            let [top, bottom, left, right] = edges(shape, [0.05, 0.3, 0.0], lying).unwrap();
            assert!(bottom - top < 5 && right - left > 14, "{shape:?} acostada");
        }
        for shape in [Shape::Box, Shape::Ellipsoid, Shape::Mesh(0)] {
            let [top, bottom, left, right] = edges(shape, [0.05, 0.3, 0.1], STRAIGHT).unwrap();
            assert!(right - left > 14 && (4..8).contains(&(bottom - top)), "{shape:?}");
        }
        // Un cilindro visto desde la punta es un círculo.
        let facing = [0.5f32.sqrt(), 0.0, 0.5f32.sqrt(), 0.0];
        let [top, bottom, left, right] = edges(Shape::Cylinder, [0.1, 0.02, 0.0], facing).unwrap();
        assert_eq!((bottom - top, right - left), (4, 4));
    }

    #[test]
    fn the_floor_is_below_and_the_sky_above() {
        let image = look(Shape::Plane, [0.0; 3], [0.0; 3], STRAIGHT);
        assert!(image[..WIDTH * 20].iter().all(|v| *v == (SKY * 255.0).round() as u8));
        assert!(image[WIDTH * 25..].iter().all(|v| *v < 30));
        // Desde dentro de una caja no se la ve: así no tapa la cabeza propia.
        assert_eq!(dark(&look(Shape::Box, [2.0; 3], [0.0, 0.0, 1.0], STRAIGHT)), None);
        assert_eq!(dark(&look(Shape::Capsule, [0.5, 1.0, 0.0], [0.0, 0.0, 1.0], STRAIGHT)), None);
    }

    #[test]
    fn images_are_packed_in_base64() {
        for (bytes, text) in
            [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")]
        {
            assert_eq!(base64(bytes.as_bytes()), text);
        }
    }
}
