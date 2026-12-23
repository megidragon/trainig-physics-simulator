//! Canales: el nombre con el que se lee cada cosa que el cuerpo puede sentir.

use anyhow::{Result, bail};

use crate::RigidInfo;

/// Magnitud que se puede leer de un mundo. Los valores van en unidades del sistema
/// internacional y, salvo que se indique, en los ejes del mundo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quantity {
    JointPosition,
    JointVelocity,
    /// Centro de masa.
    BodyPosition,
    /// Cuaternión `(w, x, y, z)`.
    BodyRotation,
    /// Del centro de masa.
    BodyVelocity,
    BodySpin,
    /// Velocidad angular en los ejes del cuerpo: lo que mide un giróscopo.
    BodyOwnSpin,
    /// Aceleración con gravedad en los ejes del cuerpo: lo que mide un acelerómetro.
    BodyOwnAcceleration,
    /// Suma de las fuerzas normales de todos sus contactos.
    BodyContact,
    Sensor,
    MuscleLength,
    MuscleVelocity,
    MuscleForce,
    /// Lo que calcula un medidor.
    Measure,
}

/// Uno o varios números consecutivos de una magnitud.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel {
    pub quantity: Quantity,
    /// Cuál de las articulaciones, cuerpos, sensores o motores.
    pub index: usize,
    /// Primer componente que se lee.
    pub first: usize,
    /// Cantidad de componentes.
    pub len: usize,
}

/// Un canal disponible en una escena.
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelInfo {
    pub name: String,
    pub unit: &'static str,
    pub channel: Channel,
}

impl RigidInfo {
    /// Todos los canales que se pueden leer. No incluye las órdenes a los motores.
    pub fn channels(&self) -> Vec<ChannelInfo> {
        use Quantity::*;
        let mut list = Vec::new();
        let mut add = |name: String, unit, quantity, index, len| {
            list.push(ChannelInfo {
                name,
                unit,
                channel: Channel { quantity, index, first: 0, len },
            })
        };
        for (i, joint) in self.joints.iter().enumerate() {
            let [position, velocity] = joint.kind.sizes();
            let [angle, speed] = joint.kind.units();
            add(format!("articulacion/{}/angulo", joint.name), angle, JointPosition, i, position);
            add(
                format!("articulacion/{}/velocidad", joint.name),
                speed,
                JointVelocity,
                i,
                velocity,
            );
        }
        // El primero es el entorno fijo.
        for (i, body) in self.bodies.iter().enumerate().skip(1) {
            for (what, unit, quantity, len) in [
                ("posicion", "m", BodyPosition, 3),
                ("rotacion", "cuaternión", BodyRotation, 4),
                ("velocidad", "m/s", BodyVelocity, 3),
                ("giro", "rad/s", BodySpin, 3),
                ("giro_propio", "rad/s", BodyOwnSpin, 3),
                ("aceleracion_propia", "m/s²", BodyOwnAcceleration, 3),
                ("contacto", "N", BodyContact, 1),
            ] {
                add(format!("cuerpo/{}/{what}", body.name), unit, quantity, i, len);
            }
        }
        for (i, sensor) in self.sensors.iter().enumerate() {
            add(format!("sensor/{}", sensor.name), "la del sensor", Sensor, i, sensor.len);
        }
        for (i, actuator) in self.actuators.iter().enumerate() {
            for (what, unit, quantity) in [
                ("largo", "m o rad", MuscleLength),
                ("velocidad", "m/s o rad/s", MuscleVelocity),
                ("fuerza", "N o N·m", MuscleForce),
            ] {
                add(format!("musculo/{}/{what}", actuator.name), unit, quantity, i, 1);
            }
        }
        for (i, named) in self.measures.iter().enumerate() {
            let unit = if named.measure.flag { "1 si se cumple" } else { named.measure.unit };
            add(named.channel.clone(), unit, Measure, i, 1);
        }
        list
    }

    /// Busca un canal por su nombre. Admite un componente al final: `…/x`, `…/y`, `…/z`,
    /// `…/w`, o su número desde cero.
    pub fn channel(&self, name: &str) -> Result<Channel> {
        let all = self.channels();
        let find = |name: &str| all.iter().find(|c| c.name == name).map(|c| c.channel);
        if let Some(channel) = find(name) {
            return Ok(channel);
        }
        if let Some((base, component)) = name.rsplit_once('/')
            && let Some(channel) = find(base)
        {
            let axes = if channel.quantity == Quantity::BodyRotation { "wxyz" } else { "xyz" };
            let first = match component.parse() {
                Ok(number) => Some(number),
                Err(_) if component.len() == 1 => axes.find(component),
                Err(_) => None,
            };
            match first {
                Some(first) if first < channel.len => {
                    return Ok(Channel { first, len: 1, ..channel });
                }
                _ => bail!("{base} tiene {} valores: {component} no es uno de ellos", channel.len),
            }
        }
        bail!("no existe {name}.{}", similar(name, all.iter().map(|c| c.name.as_str())))
    }

    /// Busca un motor o músculo por su nombre, escrito como `motor/<nombre>`.
    pub fn motor(&self, name: &str) -> Result<usize> {
        let names: Vec<_> = self.actuators.iter().map(|a| format!("motor/{}", a.name)).collect();
        match names.iter().position(|n| n == name) {
            Some(index) => Ok(index),
            None => {
                bail!("no existe {name}.{}", similar(name, names.iter().map(String::as_str)))
            }
        }
    }
}

/// Texto con los nombres más parecidos, para agregar a un error. Vacío si no hay ninguno.
pub fn similar<'a>(name: &str, known: impl Iterator<Item = &'a str>) -> String {
    let mut known: Vec<_> = known.map(|k| (distance(name, k), k)).collect();
    known.sort();
    known.retain(|(distance, _)| *distance <= name.chars().count() / 2);
    let names: Vec<_> = known.iter().take(3).map(|(_, name)| *name).collect();
    if names.is_empty() { String::new() } else { format!(" Parecidos: {}", names.join(", ")) }
}

/// Cantidad de letras que hay que cambiar, agregar o quitar para pasar de uno a otro.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let change = diagonal + usize::from(x != *y);
            diagonal = row[j + 1];
            row[j + 1] = change.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Actuator, Body, Joint, JointKind, Sensor};

    fn info() -> RigidInfo {
        let body = |name: &str| Body { name: name.into(), ..Default::default() };
        RigidInfo {
            bodies: vec![body("mundo"), body("cabeza")],
            joints: vec![Joint {
                name: "codo".into(),
                body: 1,
                kind: JointKind::Hinge,
                range: None,
            }],
            // Al unir modelos, MuJoCo antepone un prefijo que puede llevar barras.
            sensors: vec![Sensor { name: "brazo/palma".into(), len: 3 }],
            actuators: vec![Actuator { name: "biceps".into(), range: None }],
            ..Default::default()
        }
    }

    #[test]
    fn finds_channels_and_their_components() {
        let info = info();
        let channel = |name: &str| info.channel(name).unwrap();
        assert_eq!(channel("articulacion/codo/angulo").quantity, Quantity::JointPosition);
        assert_eq!(channel("cuerpo/cabeza/giro").len, 3);
        let up = channel("cuerpo/cabeza/giro/z");
        assert_eq!((up.first, up.len), (2, 1));
        assert_eq!(channel("cuerpo/cabeza/rotacion/w").first, 0);
        assert_eq!(channel("sensor/brazo/palma").len, 3);
        assert_eq!(channel("sensor/brazo/palma/1").first, 1);
        assert_eq!(info.motor("motor/biceps").unwrap(), 0);
        for info in info.channels() {
            assert_eq!(channel(&info.name), info.channel);
        }
    }

    #[test]
    fn suggests_similar_names() {
        let error = |name| info().channel(name).unwrap_err().to_string();
        assert!(error("articulacion/coda/angulo").contains("Parecidos: articulacion/codo/angulo"));
        assert!(error("cuerpo/cabeza/giro/t").contains("tiene 3 valores"));
        assert!(error("cuerpo/cabeza/giro/3").contains("tiene 3 valores"));
        assert!(!error("xyz").contains("Parecidos"));
        assert!(info().motor("motor/bisep").unwrap_err().to_string().contains("motor/biceps"));
    }
}
