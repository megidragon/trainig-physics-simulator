//! Medidores de tareas: cuánto falta para algo que un cuerpo tiene que lograr.
//!
//! Dicen solo lo que pasa en este instante. Cuánto tiempo se mantuvo, o cuántas veces, lo
//! cuenta quien los lee.

use anyhow::{Context, Result};
use sim_core::{Channel, Kind, Measure, Meter, Param, ParamKind, Params, RigidInfo, Spec};

/// Los medidores de este crate.
pub fn meters() -> Vec<Kind<dyn Meter>> {
    vec![reach(), upright(), look(), hold()]
}

type Compute = Box<dyn Fn(&[f32], &mut [f32]) + Send>;

/// Un medidor es lo que lee, lo que entrega y la cuenta que los une.
struct Task {
    reads: Vec<Channel>,
    measures: Vec<Measure>,
    compute: Compute,
}

impl Meter for Task {
    fn reads(&self) -> &[Channel] {
        &self.reads
    }

    fn measures(&self) -> &[Measure] {
        &self.measures
    }

    fn measure(&self, inputs: &[f32], out: &mut [f32]) {
        (self.compute)(inputs, out);
    }
}

fn kind(
    id: &str,
    name: &str,
    help: &str,
    params: Vec<Param>,
    build: impl Fn(&Params, &RigidInfo) -> Result<Task> + Send + Sync + 'static,
) -> Kind<dyn Meter> {
    let spec = Spec { id: id.into(), name: name.into(), help: help.into(), params };
    let build = move |params: &Params, info: &RigidInfo| -> Result<Box<dyn Meter>> {
        Ok(Box::new(build(params, info)?))
    };
    Kind::new(spec, build).expect("la descripción es válida")
}

fn body(id: &str, name: &str, help: &str) -> Param {
    Param::new(id, name, ParamKind::Text).help(help)
}

fn length(id: &str, name: &str, default: f64, help: &str) -> Param {
    Param::new(id, name, ParamKind::POSITIVE).default(default).unit("m").help(help)
}

/// Un ángulo de 0 a 180°.
fn angle(id: &str, name: &str, default: f64, help: &str) -> Param {
    let kind = ParamKind::Number { min: Some(0.0), max: Some(180.0), integer: false };
    Param::new(id, name, kind).default(default).unit("°").help(help)
}

/// El canal de un cuerpo que indica un parámetro.
fn channel(params: &Params, info: &RigidInfo, id: &str, what: &str) -> Result<Channel> {
    info.channel(&format!("cuerpo/{}/{what}", params.text(id))).with_context(|| id.to_owned())
}

fn measure(id: &str, name: &str, unit: &'static str) -> Measure {
    Measure { id: id.into(), name: name.into(), unit, flag: false }
}

fn done() -> Measure {
    Measure { flag: true, ..measure("logrado", "Logrado", "") }
}

fn flag(yes: bool) -> f32 {
    f32::from(u8::from(yes))
}

fn reach() -> Kind<dyn Meter> {
    let params = vec![
        body("cuerpo", "Cuerpo", "El que tiene que llegar"),
        body("destino", "Destino", "Cuerpo que marca a dónde"),
        length("radio", "Radio", 0.05, "A qué distancia se da por bueno"),
        Param::new("plano", "Solo en el suelo", ParamKind::Switch)
            .default(false)
            .help("No cuenta la diferencia de altura"),
    ];
    let help = "Cuánto le falta a un cuerpo para llegar a otro";
    kind("llegar", "Llegar a un lugar", help, params, |params, info| {
        let radius = params.number("radio") as f32;
        let flat = if params.switch("plano") { 0.0 } else { 1.0 };
        Ok(Task {
            reads: vec![
                channel(params, info, "cuerpo", "posicion")?,
                channel(params, info, "destino", "posicion")?,
            ],
            measures: vec![measure("distancia", "Distancia", "m"), done()],
            compute: Box::new(move |inputs, out| {
                let gap = [0, 1, 2].map(|i| inputs[i + 3] - inputs[i]);
                let distance = length_of([gap[0], gap[1], gap[2] * flat]);
                out.copy_from_slice(&[distance, flag(distance <= radius)]);
            }),
        })
    })
}

fn upright() -> Kind<dyn Meter> {
    let params = vec![
        body("cuerpo", "Cuerpo", "El que tiene que mantenerse erguido"),
        length("altura", "Altura", 0.0, "Desde qué altura cuenta"),
        angle("inclinacion", "Inclinación", 20.0, "Hasta cuánto puede inclinarse"),
    ];
    let help = "Si un cuerpo está alto y derecho";
    kind("erguido", "Mantenerse erguido", help, params, |params, info| {
        let height = params.number("altura") as f32;
        let most = params.number("inclinacion") as f32;
        Ok(Task {
            reads: vec![
                channel(params, info, "cuerpo", "posicion")?,
                channel(params, info, "cuerpo", "rotacion")?,
            ],
            measures: vec![
                measure("altura", "Altura", "m"),
                measure("inclinacion", "Inclinación", "°"),
                measure("adelante", "Hacia adelante", "°"),
                done(),
            ],
            compute: Box::new(move |inputs, out| {
                // La vertical del mundo, vista desde el cuerpo.
                let up = turn_back(&inputs[3..7], [0.0, 0.0, 1.0]);
                let tilt = up[2].clamp(-1.0, 1.0).acos().to_degrees();
                let forward = (-up[0]).atan2(up[2]).to_degrees();
                let good = inputs[2] >= height && tilt <= most;
                out.copy_from_slice(&[inputs[2], tilt, forward, flag(good)]);
            }),
        })
    })
}

fn look() -> Kind<dyn Meter> {
    let params = vec![
        body("cuerpo", "Cuerpo", "El que mira, hacia su propio +x"),
        body("objeto", "Objeto", "Lo que tiene que mirar"),
        angle("margen", "Margen", 15.0, "Hasta cuánto puede desviarse"),
    ];
    let help = "Hacia dónde queda una cosa para quien la mira";
    kind("mirar", "Mirar algo", help, params, |params, info| {
        let margin = params.number("margen") as f32;
        Ok(Task {
            reads: vec![
                channel(params, info, "cuerpo", "posicion")?,
                channel(params, info, "cuerpo", "rotacion")?,
                channel(params, info, "objeto", "posicion")?,
            ],
            measures: vec![
                measure("angulo", "Desvío", "°"),
                measure("derecha", "Queda a la derecha", "°"),
                measure("arriba", "Queda arriba", "°"),
                done(),
            ],
            compute: Box::new(move |inputs, out| {
                let gap = [0, 1, 2].map(|i| inputs[i + 7] - inputs[i]);
                let seen = turn_back(&inputs[3..7], gap);
                let away = length_of(seen).max(1e-6);
                let off = (seen[0] / away).clamp(-1.0, 1.0).acos().to_degrees();
                let right = (-seen[1]).atan2(seen[0]).to_degrees();
                let above = (seen[2] / away).clamp(-1.0, 1.0).asin().to_degrees();
                out.copy_from_slice(&[off, right, above, flag(off <= margin)]);
            }),
        })
    })
}

fn hold() -> Kind<dyn Meter> {
    let params = vec![
        body("objeto", "Objeto", "Lo que hay que sostener"),
        body("mano", "Mano", "Cuerpo que marca el centro del agarre"),
        length("altura", "Altura", 0.0, "Desde qué altura cuenta el objeto"),
        length("radio", "Radio", 0.06, "Hasta dónde puede estar de la mano"),
    ];
    let help = "Si un objeto está en el aire y en la mano";
    kind("sostener", "Sostener un objeto", help, params, |params, info| {
        let height = params.number("altura") as f32;
        let radius = params.number("radio") as f32;
        Ok(Task {
            reads: vec![
                channel(params, info, "objeto", "posicion")?,
                channel(params, info, "mano", "posicion")?,
            ],
            measures: vec![
                measure("mano", "Mano al objeto", "m"),
                measure("altura", "Altura del objeto", "m"),
                done(),
            ],
            compute: Box::new(move |inputs, out| {
                let away = length_of([0, 1, 2].map(|i| inputs[i] - inputs[i + 3]));
                let good = inputs[2] >= height && away <= radius;
                out.copy_from_slice(&[away, inputs[2], flag(good)]);
            }),
        })
    })
}

fn length_of(v: [f32; 3]) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>().sqrt()
}

/// Un vector del mundo, visto desde un cuerpo con esa rotación `(w, x, y, z)`.
fn turn_back(rotation: &[f32], [a, b, c]: [f32; 3]) -> [f32; 3] {
    let &[w, x, y, z] = rotation else { unreachable!("una rotación tiene cuatro números") };
    [
        a * (1.0 - 2.0 * (y * y + z * z)) + b * 2.0 * (x * y + w * z) + c * 2.0 * (x * z - w * y),
        a * 2.0 * (x * y - w * z) + b * (1.0 - 2.0 * (x * x + z * z)) + c * 2.0 * (y * z + w * x),
        a * 2.0 * (x * z + w * y) + b * 2.0 * (y * z - w * x) + c * (1.0 - 2.0 * (x * x + y * y)),
    ]
}

#[cfg(test)]
mod tests {
    use sim_core::Body;

    use super::*;

    /// Mide con el medidor `id`, donde cada cuerpo se llama como su parámetro.
    fn take(id: &str, numbers: &[(&str, f64)], inputs: &[f32]) -> Vec<f32> {
        let kinds = meters();
        let kind = kinds.iter().find(|kind| kind.spec().id == id).unwrap();
        let mut params = Params::default();
        let mut bodies = vec![Body { name: "mundo".into(), ..Default::default() }];
        for param in kind.spec().params.iter().filter(|p| p.kind == ParamKind::Text) {
            params.set(&param.id, param.id.as_str());
            bodies.push(Body { name: param.id.clone(), ..Default::default() });
        }
        for (id, value) in numbers {
            params.set(id, *value);
        }
        kind.spec().complete(&mut params).unwrap();
        let info = RigidInfo { bodies, ..Default::default() };
        let meter = kind.build(&params, &info).unwrap();
        let mut out = vec![0.0; meter.measures().len()];
        meter.measure(inputs, &mut out);
        out
    }

    /// Rotación de `degrees` alrededor de un eje: 0 es x, 1 es y, 2 es z.
    fn turn(axis: usize, degrees: f32) -> [f32; 4] {
        let half = degrees.to_radians() / 2.0;
        let mut rotation = [half.cos(), 0.0, 0.0, 0.0];
        rotation[axis + 1] = half.sin();
        rotation
    }

    fn near(found: &[f32], expected: &[f32]) {
        let close = found.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-3);
        assert!(close && found.len() == expected.len(), "{found:?} en vez de {expected:?}");
    }

    #[test]
    fn reaching_is_being_near() {
        let inputs = [1.0, 0.0, 0.9, 1.0, 0.04, 0.9];
        near(&take("llegar", &[], &inputs), &[0.04, 1.0]);
        near(&take("llegar", &[("radio", 0.03)], &inputs), &[0.04, 0.0]);
        near(&take("llegar", &[], &[0.0, 0.0, 0.9, 0.3, 0.4, 0.9]), &[0.5, 0.0]);
    }

    #[test]
    fn upright_means_high_and_straight() {
        let at = |axis, degrees| {
            let inputs = [&[0.0, 0.0, 1.0][..], &turn(axis, degrees)].concat();
            take("erguido", &[("altura", 0.8)], &inputs)
        };
        near(&at(2, 90.0), &[1.0, 0.0, 0.0, 1.0]);
        // Girar hacia +y lleva la cabeza hacia +x: adelante.
        near(&at(1, 15.0), &[1.0, 15.0, 15.0, 1.0]);
        near(&at(1, -30.0), &[1.0, 30.0, -30.0, 0.0]);
        near(&at(0, 45.0), &[1.0, 45.0, 0.0, 0.0]);
        let low = [&[0.0, 0.0, 0.3][..], &turn(0, 0.0)].concat();
        near(&take("erguido", &[("altura", 0.8)], &low), &[0.3, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn looking_knows_the_side() {
        let at = |rotation: [f32; 4], object: [f32; 3]| {
            take("mirar", &[], &[&[0.0, 0.0, 1.0][..], &rotation, &object].concat())
        };
        near(&at(turn(2, 0.0), [2.0, 0.0, 1.0]), &[0.0, 0.0, 0.0, 1.0]);
        // Una cosa en -y queda a la derecha de quien mira a +x.
        near(&at(turn(2, 0.0), [1.0, -1.0, 1.0]), &[45.0, 45.0, 0.0, 0.0]);
        // Y delante de quien ya giró hacia allí.
        near(&at(turn(2, -45.0), [1.0, -1.0, 1.0]), &[0.0, 0.0, 0.0, 1.0]);
        near(&at(turn(2, 0.0), [1.0, 0.0, 2.0]), &[45.0, 0.0, 45.0, 0.0]);
    }

    #[test]
    fn holding_is_lifted_and_in_the_hand() {
        let at = |object: f32, hand: f32| {
            let inputs = [0.3, 0.0, object, 0.3, 0.0, hand];
            take("sostener", &[("altura", 0.7)], &inputs)
        };
        near(&at(0.8, 0.82), &[0.02, 0.8, 1.0]);
        near(&at(0.65, 0.65), &[0.0, 0.65, 0.0]);
        near(&at(0.8, 1.0), &[0.2, 0.8, 0.0]);
    }
}
