use std::collections::VecDeque;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

/// Cuántos resultados se recuerdan para saber cómo va últimamente.
const RECENT: usize = 100;

/// Cómo se repite una tarea: cada mundo vuelve a empezar por su cuenta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repeat {
    /// La medida que dice si se logró, por su lugar en
    /// [`RigidInfo::measures`](crate::RigidInfo::measures). Se cumple si es mayor que cero.
    pub goal: usize,
    /// Pasos que dura un intento sin éxito.
    pub limit: u64,
    /// Pasos que sigue después de lograrlo, para que quien aprende llegue a sentirlo.
    pub linger: u64,
}

/// Cuentas de todos los mundos juntos.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub finished: u64,
    pub achieved: u64,
    /// De los últimos terminados, hasta 100.
    pub recent: usize,
    pub recent_achieved: usize,
}

/// El intento en curso de un mundo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Current {
    #[serde(rename = "numero")]
    pub number: u64,
    /// Paso en el que empezó.
    #[serde(rename = "desde")]
    pub start: u64,
    /// Paso en el que se logró, si ya se logró.
    #[serde(rename = "logrado")]
    pub achieved: Option<u64>,
}

/// Los intentos de todos los mundos.
#[derive(Debug)]
pub struct Attempts {
    repeat: Repeat,
    state: State,
}

/// Lo que hace falta para continuar.
#[derive(Debug, Serialize, Deserialize)]
struct State {
    #[serde(rename = "en_curso")]
    worlds: Vec<Current>,
    #[serde(rename = "terminados")]
    finished: u64,
    #[serde(rename = "logrados")]
    achieved: u64,
    #[serde(rename = "ultimos")]
    recent: VecDeque<bool>,
}

impl State {
    fn new(worlds: usize) -> Self {
        let worlds = vec![Current::default(); worlds];
        Self { worlds, finished: 0, achieved: 0, recent: VecDeque::new() }
    }
}

impl Attempts {
    pub(crate) fn new(repeat: Repeat, worlds: usize) -> Self {
        Self { repeat, state: State::new(worlds) }
    }

    pub fn tally(&self) -> Tally {
        let State { finished, achieved, recent, .. } = &self.state;
        Tally {
            finished: *finished,
            achieved: *achieved,
            recent: recent.len(),
            recent_achieved: recent.iter().filter(|achieved| **achieved).count(),
        }
    }

    pub fn current(&self, world: usize) -> Current {
        self.state.worlds[world]
    }

    pub(crate) fn reset(&mut self) {
        *self = Self::new(self.repeat, self.state.worlds.len());
    }

    /// Anota lo que pasa en `tick`, con las medidas de todos los mundos. Devuelve los que
    /// tienen que volver a empezar y el número de su próximo intento, en orden.
    pub(crate) fn check(&mut self, tick: u64, measured: &[f32]) -> Vec<(usize, u64)> {
        let Repeat { goal, limit, linger } = self.repeat;
        let width = measured.len() / self.state.worlds.len();
        let mut starts = Vec::new();
        for (world, current) in self.state.worlds.iter_mut().enumerate() {
            // Lo que se cumple antes de moverse no es un logro.
            if tick == current.start {
                continue;
            }
            if current.achieved.is_none() && measured[world * width + goal] > 0.0 {
                current.achieved = Some(tick);
            }
            let (since, wait) = match current.achieved {
                Some(achieved) => (achieved, linger),
                None => (current.start, limit),
            };
            if tick - since < wait {
                continue;
            }
            let achieved = current.achieved.is_some();
            self.state.finished += 1;
            self.state.achieved += achieved as u64;
            if self.state.recent.len() == RECENT {
                self.state.recent.pop_front();
            }
            self.state.recent.push_back(achieved);
            *current = Current { number: current.number + 1, start: tick, achieved: None };
            starts.push((world, current.number));
        }
        starts
    }

    pub(crate) fn save(&self) -> Vec<u8> {
        serde_json::to_vec(&self.state).expect("siempre es válido")
    }

    /// Lee lo que devolvió [`save`](Self::save), sin aplicarlo.
    pub(crate) fn decode(&self, bytes: &[u8]) -> Result<Self> {
        let state: State = serde_json::from_slice(bytes).context("intentos ilegibles")?;
        ensure!(
            state.worlds.len() == self.state.worlds.len(),
            "los intentos son de otra cantidad de mundos"
        );
        Ok(Self { repeat: self.repeat, state })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_world_starts_again_on_its_own() {
        let mut attempts = Attempts::new(Repeat { goal: 1, limit: 50, linger: 20 }, 2);
        // El primer mundo lo logra en el paso 30; el segundo, nunca.
        let mut check = |tick: u64| {
            let done = if tick == 30 { 1.0 } else { 0.0 };
            attempts.check(tick, &[9.0, done, 9.0, 0.0])
        };
        for tick in [0, 10, 20, 30, 40] {
            assert!(check(tick).is_empty(), "{tick}");
        }
        assert_eq!(check(50), [(0, 1), (1, 1)]);
        assert!(check(90).is_empty());
        assert_eq!(check(100), [(0, 2), (1, 2)]);

        let tally = Tally { finished: 4, achieved: 1, recent: 4, recent_achieved: 1 };
        assert_eq!(attempts.tally(), tally);
        let copy = attempts.decode(&attempts.save()).unwrap();
        assert_eq!((copy.tally(), copy.current(1)), (tally, attempts.current(1)));
        assert!(Attempts::new(attempts.repeat, 3).decode(&attempts.save()).is_err());
        attempts.reset();
        assert_eq!((attempts.tally(), attempts.current(0)), Default::default());
    }

    #[test]
    fn a_goal_met_before_moving_does_not_count() {
        let mut attempts = Attempts::new(Repeat { goal: 0, limit: 50, linger: 0 }, 1);
        assert!(attempts.check(0, &[1.0]).is_empty());
        assert_eq!(attempts.check(10, &[1.0]), [(0, 1)]);
        assert!(attempts.check(10, &[1.0]).is_empty());
    }
}
