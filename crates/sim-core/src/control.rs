use crate::{RigidInfo, rng};

/// Quién mueve los actuadores mientras no hay una red entrenada.
///
/// El control es función del tick y la semilla, sin estado propio.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Control {
    /// Los actuadores reciben cero.
    #[default]
    None,
    /// Onda por actuador: `centro + amplitud · sen(2π(frecuencia·t + fase))`.
    /// Las listas se repiten si son más cortas que la cantidad de actuadores. La
    /// frecuencia va en hercios y la fase en vueltas.
    Sine { frequency: f64, amplitude: Vec<f64>, center: Vec<f64>, phase: Vec<f64> },
    /// Valor al azar dentro del rango de cada actuador, distinto en cada mundo.
    /// `amplitude` es la fracción del rango que se usa, y `period`, los segundos que se
    /// mantiene cada valor.
    Random { amplitude: f64, period: f64 },
}

const STREAM: u64 = 0x0063_6f6e_7472_6f6c;

impl Control {
    /// Cada cuántos pasos cambia el control. `None` si nunca cambia.
    pub(crate) fn interval(&self, dt: f64) -> Option<u64> {
        match self {
            Control::None => None,
            Control::Sine { .. } => Some(ticks(0.01, dt)),
            Control::Random { period, .. } => Some(ticks(*period, dt)),
        }
    }

    pub(crate) fn fill(&self, tick: u64, seed: u64, info: &RigidInfo, out: &mut [f32]) {
        let actuators = info.actuators.len();
        if actuators == 0 {
            return;
        }
        for (world, row) in out.chunks_exact_mut(actuators).enumerate() {
            for (i, value) in row.iter_mut().enumerate() {
                *value = match self {
                    Control::None => 0.0,
                    Control::Sine { frequency, amplitude, center, phase } => {
                        let turns = frequency * tick as f64 * info.dt + at(phase, i);
                        at(center, i) + at(amplitude, i) * (std::f64::consts::TAU * turns).sin()
                    }
                    Control::Random { amplitude, .. } => {
                        let [low, high] = info.actuators[i].range.unwrap_or([-1.0, 1.0]);
                        let noise = rng::symmetric(seed, &[STREAM, world as u64, i as u64, tick]);
                        0.5 * (low + high) + 0.5 * (high - low) * amplitude * noise
                    }
                } as f32;
            }
        }
    }
}

fn ticks(seconds: f64, dt: f64) -> u64 {
    ((seconds / dt).round() as u64).max(1)
}

fn at(values: &[f64], i: usize) -> f64 {
    if values.is_empty() { 0.0 } else { values[i % values.len()] }
}
