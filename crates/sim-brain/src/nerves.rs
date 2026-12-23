use std::{collections::BTreeMap, fmt, path::Path};

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::Value;
use sim_core::{Channel, RigidInfo, similar};

use crate::eye::Eye;

const FORMAT: u32 = 1;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    formato: u32,
    #[serde(default)]
    siente: BTreeMap<String, toml::Value>,
    #[serde(default)]
    mueve: BTreeMap<String, toml::Value>,
}

/// La traducción entre el cuerpo y el cerebro, lista para usarse en cada turno.
#[derive(Debug)]
pub struct Nerves {
    /// Lo que se lee del cuerpo, en el orden en que lo citan los sentidos y sin repetir.
    channels: Vec<Channel>,
    /// Campo del mensaje y de dónde sale.
    senses: Vec<(Field, Sense)>,
    /// Motor y de qué campo de la respuesta sale.
    moves: Vec<(usize, Signal<Field>)>,
}

/// Lugar de un canal dentro de una fila de lecturas.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Slot {
    pub first: usize,
    pub len: usize,
}

#[derive(Debug)]
enum Sense {
    Signal(Signal<Slot>),
    Eye(Box<Eye>),
}

/// De dónde sale un valor.
#[derive(Debug)]
enum Signal<S> {
    Fixed(Value),
    /// Promedio de varios orígenes, llevado a otra escala.
    Mean(Vec<S>, Scale),
    List(Vec<Signal<S>>),
}

#[derive(Clone, Debug)]
enum Scale {
    Factor(f64),
    /// Puntos `[origen, destino]` unidos por rectas, de menor a mayor. No se sale de ellos.
    Points(Vec<[f64; 2]>),
}

impl Scale {
    fn apply(&self, value: f64) -> f64 {
        match self {
            Scale::Factor(factor) => value * factor,
            Scale::Points(points) => {
                let next = points.partition_point(|[x, _]| *x <= value).clamp(1, points.len() - 1);
                let ([low, from], [high, to]) = (points[next - 1], points[next]);
                from + ((value - low) / (high - low)).clamp(0.0, 1.0) * (to - from)
            }
        }
    }
}

impl Nerves {
    pub fn load(path: &Path, info: &RigidInfo) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("no se pudo leer {}", path.display()))?;
        Self::parse(&text, info).with_context(|| format!("en {}", path.display()))
    }

    fn parse(text: &str, info: &RigidInfo) -> Result<Self> {
        let file: File = toml::from_str(text)?;
        ensure!(file.formato == FORMAT, "formato {} no soportado", file.formato);
        let (mut channels, mut width) = (Vec::new(), 0);
        let mut slots: Vec<Slot> = Vec::new();
        let mut slot = |name: &str| {
            let channel = info.channel(name)?;
            // Los dos ojos miran los mismos cuerpos.
            if let Some(known) = channels.iter().position(|known| *known == channel) {
                return Ok(slots[known]);
            }
            let slot = Slot { first: width, len: channel.len };
            channels.push(channel);
            slots.push(slot);
            width += channel.len;
            Ok(slot)
        };
        let mut senses = Vec::new();
        for (field, value) in &file.siente {
            let sense = match value.as_table().filter(|table| table.contains_key("ojo")) {
                Some(table) => Eye::parse(table, info, &mut slot).map(|e| Sense::Eye(Box::new(e))),
                None => Signal::parse(value, &mut slot)
                    .and_then(|signal| signal.check().map(|()| Sense::Signal(signal))),
            };
            let sense = sense.with_context(|| format!("siente.\"{field}\""))?;
            senses.push((Field::parse(field)?, sense));
        }
        // Los elementos de una lista se agregan en orden.
        senses.sort_by(|(a, _), (b, _)| a.0.cmp(&b.0));
        let mut trial = Value::Null;
        for (field, _) in &senses {
            field.insert(&mut trial, Value::Bool(true))?;
        }
        let mut moves = Vec::new();
        for (motor, value) in &file.mueve {
            let entry = || format!("mueve.\"{motor}\"");
            let signal = Signal::parse(value, &mut Field::parse).with_context(entry)?;
            let scalar = match &signal {
                Signal::Fixed(value) => value.is_number(),
                Signal::Mean(..) => true,
                Signal::List(_) => false,
            };
            ensure!(scalar, "{}: un motor recibe un solo número", entry());
            moves.push((info.motor(motor)?, signal));
        }
        Ok(Self { channels, senses, moves })
    }

    pub fn channels(&self) -> &[Channel] {
        &self.channels
    }

    /// Lo que el cerebro va a sentir, a partir de una fila de lecturas.
    pub fn sense(&self, inputs: &[f32]) -> Result<Value> {
        ensure!(
            inputs.iter().all(|v| v.is_finite()),
            "el cuerpo dio valores inválidos: la simulación se volvió inestable"
        );
        let mut message = Value::Object(Default::default());
        for (field, sense) in &self.senses {
            let value = match sense {
                Sense::Signal(signal) => signal.read(inputs),
                Sense::Eye(eye) => eye.look(inputs),
            };
            field.insert(&mut message, value)?;
        }
        Ok(message)
    }

    /// Las órdenes a los motores que corresponden a una respuesta. Las que no menciona el
    /// archivo quedan como están.
    pub fn act(&self, action: &Value, commands: &mut [f32]) -> Result<()> {
        for (motor, signal) in &self.moves {
            commands[*motor] = match signal {
                Signal::Mean(fields, scale) => {
                    let mut sum = 0.0;
                    for field in fields {
                        sum += field.number(action)?;
                    }
                    scale.apply(sum / fields.len() as f64) as f32
                }
                Signal::Fixed(value) => value.as_f64().unwrap_or_default() as f32,
                Signal::List(_) => unreachable!("se rechaza al leer el archivo"),
            };
            ensure!(commands[*motor].is_finite(), "el cerebro envió una orden desmedida");
        }
        Ok(())
    }
}

impl<S> Signal<S> {
    fn parse(value: &toml::Value, source: &mut impl FnMut(&str) -> Result<S>) -> Result<Self> {
        let table = match value {
            toml::Value::String(name) => {
                return Ok(Signal::Mean(vec![source(name)?], Scale::Factor(1.0)));
            }
            toml::Value::Array(items) => {
                let items = items.iter().map(|item| Self::parse(item, source));
                return Ok(Signal::List(items.collect::<Result<_>>()?));
            }
            toml::Value::Table(table) => table,
            _ => bail!("se esperaba un nombre, una lista o {{ de = … }}. Fijo es {{ valor = … }}"),
        };
        for key in table.keys() {
            ensure!(
                ["de", "valor", "escala", "rango", "a"].contains(&key.as_str()),
                "{key} no existe. Admite: de, valor, escala, rango, a"
            );
        }
        if let Some(value) = table.get("valor") {
            ensure!(table.len() == 1, "valor no se combina con otras claves");
            return Ok(Signal::Fixed(serde_json::to_value(value)?));
        }
        let sources = match table.get("de").context("falta de, o valor")? {
            toml::Value::String(name) => vec![source(name)?],
            toml::Value::Array(names) if !names.is_empty() => names
                .iter()
                .map(|name| source(name.as_str().context("de debe tener nombres")?))
                .collect::<Result<_>>()?,
            _ => bail!("de debe ser un nombre, o una lista de nombres"),
        };
        let range = |key: &str| -> Result<Option<Vec<f64>>> {
            let Some(value) = table.get(key) else { return Ok(None) };
            let numbers = value.as_array().and_then(|v| v.iter().map(number).collect());
            let numbers: Option<Vec<_>> = numbers.filter(|v: &Vec<_>| v.len() >= 2);
            Ok(Some(
                numbers.with_context(|| format!("{key} debe ser una lista de 2 números o más"))?,
            ))
        };
        let scale = match (table.get("escala"), range("rango")?, range("a")?) {
            (None, None, None) => Scale::Factor(1.0),
            (Some(factor), None, None) => {
                Scale::Factor(number(factor).context("escala debe ser un número")?)
            }
            (None, Some(from), Some(to)) => {
                ensure!(
                    from.len() == to.len(),
                    "rango y a deben tener la misma cantidad de números"
                );
                let mut points: Vec<_> = from.iter().zip(&to).map(|(x, y)| [*x, *y]).collect();
                if points[0][0] > points[1][0] {
                    points.reverse();
                }
                ensure!(
                    points.windows(2).all(|pair| pair[0][0] < pair[1][0]),
                    "los números de rango deben ir siempre subiendo, o siempre bajando"
                );
                Scale::Points(points)
            }
            _ => bail!("se usa escala, o rango junto con a"),
        };
        Ok(Signal::Mean(sources, scale))
    }
}

fn number(value: &toml::Value) -> Option<f64> {
    value.as_float().or(value.as_integer().map(|n| n as f64)).filter(|n| n.is_finite())
}

impl Signal<Slot> {
    fn check(&self) -> Result<()> {
        match self {
            Signal::Mean(slots, _) => ensure!(
                slots.iter().all(|slot| slot.len == slots[0].len),
                "solo se promedian canales con la misma cantidad de valores"
            ),
            Signal::List(items) => return items.iter().try_for_each(Self::check),
            Signal::Fixed(_) => {}
        }
        Ok(())
    }

    fn read(&self, inputs: &[f32]) -> Value {
        match self {
            Signal::Fixed(value) => value.clone(),
            Signal::List(items) => items.iter().map(|item| item.read(inputs)).collect(),
            Signal::Mean(slots, scale) => {
                let component = |i: usize| {
                    let sum: f64 = slots.iter().map(|slot| inputs[slot.first + i] as f64).sum();
                    scale.apply(sum / slots.len() as f64)
                };
                match slots[0].len {
                    1 => component(0).into(),
                    len => (0..len).map(component).collect(),
                }
            }
        }
    }
}

/// Lugar dentro de un mensaje: `articulaciones.codo_D.angulo`, o `tacto.0.presion` para el
/// primer elemento de una lista.
#[derive(Clone, Debug)]
struct Field(Vec<Step>);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    Index(usize),
    Key(String),
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (i, step) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str(".")?;
            }
            match step {
                Step::Index(index) => write!(f, "{index}")?,
                Step::Key(key) => f.write_str(key)?,
            }
        }
        Ok(())
    }
}

impl Field {
    fn parse(text: &str) -> Result<Self> {
        ensure!(text.split('.').all(|step| !step.is_empty()), "«{text}» no es un campo válido");
        let step = |step: &str| match step.parse() {
            Ok(index) => Step::Index(index),
            Err(_) => Step::Key(step.to_owned()),
        };
        Ok(Self(text.split('.').map(step).collect()))
    }

    fn insert(&self, root: &mut Value, value: Value) -> Result<()> {
        let mut place = root;
        for step in &self.0 {
            if place.is_null() {
                *place = match step {
                    Step::Index(_) => Value::Array(Vec::new()),
                    Step::Key(_) => Value::Object(Default::default()),
                };
            }
            place = match (step, place) {
                (Step::Key(key), Value::Object(map)) => map.entry(key).or_insert(Value::Null),
                (Step::Index(index), Value::Array(list)) => {
                    ensure!(*index <= list.len(), "«{self}»: falta el elemento {}", list.len());
                    if *index == list.len() {
                        list.push(Value::Null);
                    }
                    &mut list[*index]
                }
                _ => bail!("«{self}» choca con otro campo"),
            };
        }
        ensure!(place.is_null(), "«{self}» choca con otro campo");
        *place = value;
        Ok(())
    }

    fn number(&self, root: &Value) -> Result<f64> {
        let mut place = root;
        for (depth, step) in self.0.iter().enumerate() {
            let next = match step {
                Step::Key(key) => place.get(key),
                Step::Index(index) => place.get(index),
            };
            place = next.with_context(|| {
                let known = place.as_object().into_iter().flat_map(|map| map.keys());
                let name = Field(self.0[depth..=depth].to_vec()).to_string();
                let similar = similar(&name, known.map(String::as_str));
                format!("el cerebro no envió «{self}»: falta {name}.{similar}")
            })?;
        }
        place.as_f64().with_context(|| format!("el cerebro envió «{self}» sin un número: {place}"))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use sim_core::{Actuator, Body, Joint, JointKind};

    use super::*;

    fn info() -> RigidInfo {
        let motor = |name: &str| Actuator { name: name.into(), range: None };
        let body = |name: &str| Body { name: name.into(), ..Default::default() };
        RigidInfo {
            worlds: 1,
            bodies: vec![body("mundo"), body("cabeza")],
            joints: vec![Joint {
                name: "codo".into(),
                body: 1,
                kind: JointKind::Hinge,
                range: None,
            }],
            actuators: vec![motor("a"), motor("b"), motor("c")],
            ..Default::default()
        }
    }

    fn parse(text: &str) -> Result<Nerves> {
        Nerves::parse(&format!("formato = 1\n{text}"), &info())
    }

    #[test]
    fn builds_the_message_and_reads_the_answer() {
        let nerves = parse(
            r#"
            [siente]
            "articulaciones.codo_D.angulo" = { de = "articulacion/codo/angulo", rango = [2, 0], a = [-1, 1] }
            "cabeza.giro" = ["cuerpo/cabeza/giro/z", { de = "cuerpo/cabeza/giro/y", escala = -1 }]
            "cabeza.posicion" = "cuerpo/cabeza/posicion"
            "esfuerzo" = { de = ["musculo/a/fuerza", "musculo/b/fuerza"], escala = 0.5 }
            "tacto.0.parte" = { valor = "mano" }
            "tacto.0.presion" = "cuerpo/cabeza/contacto"
            "tacto.1.parte" = { valor = "pie" }
            "tramos" = { de = "cuerpo/cabeza/contacto", rango = [1, 0, -1], a = [5, 1, 0] }
            [mueve]
            "motor/a" = { de = "articulaciones.codo_D.par", escala = 40 }
            "motor/c" = { de = ["musculos.x", "musculos.y"], rango = [0, 1], a = [10, 20] }
            "#,
        )
        .unwrap();
        // Los canales van en el orden alfabético de los campos.
        let inputs = [1.5, 7.0, 3.0, 1.0, 2.0, 3.0, 4.0, 8.0, 0.25];
        assert_eq!(nerves.channels().iter().map(|c| c.len).sum::<usize>(), inputs.len());
        assert_eq!(
            nerves.sense(&inputs).unwrap(),
            json!({
                "articulaciones": {"codo_D": {"angulo": -0.5}},
                "cabeza": {"giro": [7.0, -3.0], "posicion": [1.0, 2.0, 3.0]},
                "esfuerzo": 3.0,
                "tacto": [{"parte": "mano", "presion": 0.25}, {"parte": "pie"}],
                "tramos": 2.0,
            })
        );
        let mut commands = [0.0; 3];
        let action = json!({
            "articulaciones": {"codo_D": {"par": -0.5}}, "musculos": {"x": 0.2, "y": 0.4}
        });
        nerves.act(&action, &mut commands).unwrap();
        assert_eq!(commands[..2], [-20.0, 0.0]);
        assert!((commands[2] - 13.0).abs() < 1e-5);

        let error = nerves.act(&json!({"articulaciones": {"codo_I": {}}}), &mut commands);
        let error = error.unwrap_err().to_string();
        assert!(error.contains("«articulaciones.codo_D.par»: falta codo_D. Parecidos: codo_I"));
        assert!(nerves.sense(&[f32::NAN; 9]).is_err());
    }

    #[test]
    fn long_lists_keep_their_order() {
        let list: String =
            (0..12).map(|i| format!("\"t.{i}\" = {{ valor = {i} }}\n")).collect::<String>();
        let nerves = parse(&format!("[siente]\n{list}")).unwrap();
        let expected: Vec<i32> = (0..12).collect();
        assert_eq!(nerves.sense(&[]).unwrap(), json!({ "t": expected }));
    }

    #[test]
    fn errors_say_where_and_what() {
        for (text, expected) in [
            ("[siente]\nx = \"articulacion/coda/angulo\"", "siente.\"x\": no existe"),
            ("[siente]\nx = \"articulacion/coda/angulo\"", "articulacion/codo/angulo"),
            ("[siente]\nx = { de = \"cuerpo/cabeza/giro\", escla = 2 }", "escla no existe"),
            ("[siente]\nx = { escala = 2 }", "falta de, o valor"),
            ("[siente]\nx = 3", "se esperaba un nombre"),
            ("[siente]\nx = { de = \"cuerpo/cabeza/giro\", rango = [0, 1] }", "rango junto con a"),
            (
                "[siente]\nx = { de = [\"cuerpo/cabeza/giro\", \"cuerpo/cabeza/contacto\"] }",
                "misma cantidad",
            ),
            (
                "[siente]\nx = { de = \"cuerpo/cabeza/contacto\", rango = [0, 1, 1], a = [0, 1, 2] }",
                "siempre subiendo",
            ),
            (
                "[siente]\nx = { de = \"cuerpo/cabeza/contacto\", rango = [0, 1, 2], a = [0, 1] }",
                "la misma cantidad de números",
            ),
            ("[siente]\nx = { ojo = \"cabeza\", campo = [90, 60] }", "pixeles debe ser"),
            (
                "[siente]\nx = { ojo = \"cabeza\", campo = [90, 60], pixeles = [9, 6], no_ve = [\"a\"] }",
                "no hay ningún cuerpo «a»",
            ),
            ("[siente]\nx = { valor = 1 }\n\"x.y\" = { valor = 1 }", "«x.y» choca"),
            ("[siente]\n\"x.1\" = { valor = 1 }", "falta el elemento 0"),
            ("[mueve]\n\"motor/d\" = \"par\"", "no existe motor/d"),
            ("[mueve]\n\"motor/a\" = [\"par\"]", "un solo número"),
            ("[mueve]\n\"motor/a\" = { valor = \"x\" }", "un solo número"),
            ("[mueven]", "mueven"),
        ] {
            let error = format!("{:#}", parse(text).unwrap_err());
            assert!(error.contains(expected), "{text}: {error}");
        }
        assert!(Nerves::parse("formato = 2", &info()).is_err());
    }
}
