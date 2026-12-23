use anyhow::{Context, Result};

use crate::{Channel, Kind, Param, ParamKind, Params, RigidInfo, Spec};

/// Algo que entrega un medidor.
#[derive(Clone, Debug, PartialEq)]
pub struct Measure {
    pub id: String,
    /// Nombre en el panel.
    pub name: String,
    pub unit: &'static str,
    /// Vale 1 si se cumple y 0 si no.
    pub flag: bool,
}

/// Una medida de una escena, con el nombre de su canal: `medida/<medidor>/<id>`.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedMeasure {
    pub channel: String,
    pub measure: Measure,
}

/// Mide lo que ocurre, sin tocar la física.
///
/// Lo que entrega depende solo del instante actual: así no hay nada que guardar, y medir
/// más o menos veces no cambia nada.
pub trait Meter: Send {
    /// Canales que necesita. No cambian.
    fn reads(&self) -> &[Channel];

    /// Qué entrega. No cambia.
    fn measures(&self) -> &[Measure];

    /// Mide un mundo. `inputs` trae los canales seguidos y `out`, un lugar por medida.
    fn measure(&self, inputs: &[f32], out: &mut [f32]);
}

/// Medidores activos, cada uno con el nombre de su sección en el experimento.
pub type Meters = Vec<(String, Box<dyn Meter>)>;

impl RigidInfo {
    /// La misma escena, con las medidas de esos medidores entre sus canales.
    pub fn with_meters(&self, meters: &Meters) -> Self {
        let named = |(name, meter): &(String, Box<dyn Meter>)| {
            let measures = meter.measures().iter().cloned();
            let channel = |measure: &Measure| format!("medida/{name}/{}", measure.id);
            measures
                .map(|measure| NamedMeasure { channel: channel(&measure), measure })
                .collect::<Vec<_>>()
        };
        Self { measures: meters.iter().flat_map(named).collect(), ..self.clone() }
    }
}

/// Los medidores incluidos en el simulador.
pub fn builtin_meters() -> Vec<Kind<dyn Meter>> {
    let body = |id: &str, name: &str, help: &str| Param::new(id, name, ParamKind::Text).help(help);
    let spec = Spec {
        id: "llevar".into(),
        name: "Llevar un objeto".into(),
        help: "Cuánto falta para dejar un objeto en su destino, y si ya se logró".into(),
        params: vec![
            body("objeto", "Objeto", "Cuerpo que hay que mover"),
            body("destino", "Destino", "Cuerpo que marca dónde tiene que quedar el objeto"),
            body("mano", "Mano", "Cuerpo que marca el centro del agarre"),
            Param::new("radio", "Radio", ParamKind::POSITIVE)
                .default(0.04)
                .unit("m")
                .help("A qué distancia del destino se da por bueno"),
            Param::new("separacion", "Separación", ParamKind::POSITIVE)
                .default(0.08)
                .unit("m")
                .help("Cuánto tiene que apartarse la mano para contar que lo soltó"),
        ],
    };
    let build = |params: &Params, info: &RigidInfo| -> Result<Box<dyn Meter>> {
        let channel = |id: &str, what: &str| {
            info.channel(&format!("cuerpo/{}/{what}", params.text(id)))
                .with_context(|| id.to_owned())
        };
        Ok(Box::new(Carry {
            reads: [
                channel("objeto", "posicion")?,
                channel("destino", "posicion")?,
                channel("mano", "posicion")?,
                channel("objeto", "velocidad")?,
            ],
            measures: [
                measure("mano", "Mano al objeto", "m"),
                measure("distancia", "Objeto al destino", "m"),
                measure("altura", "Altura sobre el destino", "m"),
                Measure { flag: true, ..measure("logrado", "Logrado", "") },
            ],
            radius: params.number("radio") as f32,
            clearance: params.number("separacion") as f32,
        }))
    };
    vec![Kind::new(spec, build).expect("la descripción es válida")]
}

fn measure(id: &str, name: &str, unit: &'static str) -> Measure {
    Measure { id: id.into(), name: name.into(), unit, flag: false }
}

/// Más despacio que esto, en m/s, un objeto está quieto.
const STILL: f32 = 0.05;

/// Llevar un objeto a un lugar y soltarlo ahí.
struct Carry {
    reads: [Channel; 4],
    measures: [Measure; 4],
    radius: f32,
    clearance: f32,
}

impl Meter for Carry {
    fn reads(&self) -> &[Channel] {
        &self.reads
    }

    fn measures(&self) -> &[Measure] {
        &self.measures
    }

    fn measure(&self, inputs: &[f32], out: &mut [f32]) {
        let [object, target, hand, velocity] = [0, 3, 6, 9].map(|i| &inputs[i..i + 3]);
        let distance = |a: &[f32], b: &[f32]| {
            a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt()
        };
        let (reach, left) = (distance(hand, object), distance(object, target));
        // Quieto y sin la mano cerca: si no, bastaría con pasar por encima.
        let done =
            left <= self.radius && reach >= self.clearance && distance(velocity, &[0.0; 3]) < STILL;
        out.copy_from_slice(&[reach, left, object[2] - target[2], f32::from(u8::from(done))]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Body;

    #[test]
    fn done_means_there_still_and_released() {
        let body = |name: &str| Body { name: name.into(), ..Default::default() };
        let info = RigidInfo {
            bodies: ["mundo", "cubo", "meta", "agarre"].map(body).into(),
            ..Default::default()
        };
        let kind = &builtin_meters()[0];
        let mut params = kind.spec().defaults().unwrap_or_default();
        for (id, value) in [("objeto", "cubo"), ("destino", "meta"), ("mano", "agarre")] {
            params.set(id, value);
        }
        kind.spec().complete(&mut params).unwrap();
        let meter = kind.build(&params, &info).unwrap();
        let measure = |object: [f32; 3], hand: [f32; 3], speed: f32| {
            let mut out = [0.0; 4];
            let inputs = [object, [1.0, 0.0, 0.5], hand, [speed, 0.0, 0.0]].concat();
            meter.measure(&inputs, &mut out);
            out
        };
        let (there, away) = ([1.0, 0.03, 0.5], [1.0, 0.0, 0.8]);
        assert_eq!(measure(there, away, 0.0)[3], 1.0);
        assert_eq!(measure(there, away, 0.1)[3], 0.0, "todavía se mueve");
        assert_eq!(measure(there, there, 0.0)[3], 0.0, "todavía lo sostiene");
        let [reach, left, height, done] = measure([1.0, 0.3, 0.9], [1.0, 0.3, 1.0], 0.0);
        assert!((reach - 0.1).abs() < 1e-6 && (left - 0.5).abs() < 1e-6);
        assert!((height - 0.4).abs() < 1e-6 && done == 0.0);

        params.set("objeto", "cuvo");
        let error = format!("{:#}", kind.build(&params, &info).err().unwrap());
        assert!(error.contains("objeto: no existe") && error.contains("cuerpo/cubo"), "{error}");
    }
}
