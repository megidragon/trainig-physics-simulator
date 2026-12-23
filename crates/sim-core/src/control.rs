use std::{f64::consts::TAU, time::Duration};

use anyhow::{Result, ensure};

use crate::{Channel, Kind, Param, ParamKind, RigidInfo, Spec, rng};

/// Lo que un control puede ver al decidir.
pub struct ControlContext<'a> {
    /// Pasos dados desde el inicio.
    pub tick: u64,
    /// Para derivar números al azar con [`rng`].
    pub seed: u64,
    /// Descripción de la escena, igual para todos los mundos.
    pub info: &'a RigidInfo,
    /// Los canales pedidos con [`Controller::reads`]: una fila por mundo, en ese orden.
    pub inputs: &'a [f32],
}

/// Si la próxima decisión se puede tomar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readiness {
    Ready,
    /// Falta algo que viene de fuera. La simulación espera sin avanzar.
    Waiting,
    /// No hay más decisiones: se acabó una grabación.
    Finished,
}

/// Quién mueve los motores.
///
/// Para que la simulación siga siendo reproducible, lo que decide solo puede depender del
/// contexto y de su propio estado. La excepción es quien habla con otro programa, y por eso
/// graba lo que recibe.
pub trait Controller: Send {
    /// Canales que necesita para decidir. No cambian.
    fn reads(&self) -> &[Channel] {
        &[]
    }

    /// Cada cuántos pasos decide. Mientras tanto se mantiene la última orden. Con `None`
    /// no decide nunca, y los motores quedan como los deja el modelo.
    fn interval(&self) -> Option<u64>;

    /// Espera hasta `timeout` a poder tomar la decisión del paso `tick`. Si falla, la
    /// simulación no avanza y se puede volver a intentar.
    fn wait(&mut self, _tick: u64, _timeout: Duration) -> Result<Readiness> {
        Ok(Readiness::Ready)
    }

    /// Escribe las órdenes: `mundos × motores`. Llegan en cero. Si falla, la simulación no
    /// avanza y se puede volver a intentar.
    fn decide(&mut self, ctx: &ControlContext, commands: &mut [f32]) -> Result<()>;

    /// Vuelve al estado inicial.
    fn reset(&mut self) {}

    /// Un mundo empieza otro intento, justo antes de decidir. El tiempo sigue corriendo.
    fn restart(&mut self, _world: usize) {}

    /// Estado interno, vacío si no recuerda nada entre decisiones.
    fn save(&self) -> Vec<u8> {
        Vec::new()
    }

    /// Recupera lo que devolvió [`save`](Self::save). Si falla, no cambia nada.
    fn restore(&mut self, state: &[u8]) -> Result<()> {
        ensure!(state.is_empty(), "no guarda estado, pero el archivo trae uno");
        Ok(())
    }

    /// Se llama antes de guardar un estado con ese nombre, por si hay algo más que guardar
    /// fuera del simulador. Devuelve qué pasó, para mostrarlo.
    fn checkpoint(&mut self, _name: &str) -> Option<String> {
        None
    }

    /// Cómo va, en una línea, si hay algo que contar.
    fn status(&self) -> Option<String> {
        None
    }
}

/// Los controles incluidos en el simulador.
pub fn builtin_controls() -> Vec<Kind<dyn Controller>> {
    let spec = |id: &str, name: &str, help: &str, params| Spec {
        id: id.into(),
        name: name.into(),
        help: help.into(),
        params,
    };
    let kinds = [
        Kind::new(spec("ninguno", "Ninguno", "Los motores no reciben órdenes", vec![]), |_, _| {
            boxed(Idle)
        }),
        Kind::new(
            spec(
                "azar",
                "Al azar",
                "Órdenes al azar, distintas en cada mundo",
                vec![
                    Param::new("amplitud", "Amplitud", ParamKind::FRACTION)
                        .default(0.5)
                        .help("Parte del rango de cada motor que se usa, de 0 a 1"),
                    Param::new("periodo", "Periodo", ParamKind::POSITIVE)
                        .default(0.1)
                        .unit("s")
                        .help("Cada cuánto cambia la orden"),
                ],
            ),
            |params, info| {
                boxed(Random {
                    amplitude: params.number("amplitud"),
                    interval: ticks(params.number("periodo"), info.dt),
                })
            },
        ),
        Kind::new(
            spec(
                "senoidal",
                "Ritmo fijo",
                "Una onda por motor, igual en todos los mundos",
                vec![
                    Param::new("frecuencia", "Frecuencia", ParamKind::ANY)
                        .unit("Hz")
                        .help("Ciclos por segundo"),
                    Param::new("amplitud", "Amplitud", ParamKind::PerActuator)
                        .help("Cuánto se aparta del centro"),
                    Param::new("centro", "Centro", ParamKind::PerActuator)
                        .default([])
                        .help("Valor alrededor del que oscila"),
                    Param::new("fase", "Fase", ParamKind::PerActuator)
                        .default([])
                        .help("Desfase en vueltas: 0,5 es media onda"),
                ],
            ),
            |params, info| {
                boxed(Sine {
                    frequency: params.number("frecuencia"),
                    amplitude: params.list("amplitud").into(),
                    center: params.list("centro").into(),
                    phase: params.list("fase").into(),
                    interval: ticks(0.01, info.dt),
                })
            },
        ),
    ];
    kinds.into_iter().map(|kind| kind.expect("las descripciones incluidas son válidas")).collect()
}

fn boxed(controller: impl Controller + 'static) -> Result<Box<dyn Controller>> {
    Ok(Box::new(controller))
}

struct Idle;

impl Controller for Idle {
    fn interval(&self) -> Option<u64> {
        None
    }

    fn decide(&mut self, _: &ControlContext, _: &mut [f32]) -> Result<()> {
        Ok(())
    }
}

/// Valor al azar dentro del rango de cada motor. Es función del tick: no recuerda nada.
struct Random {
    amplitude: f64,
    interval: u64,
}

const STREAM: u64 = 0x0063_6f6e_7472_6f6c;

impl Controller for Random {
    fn interval(&self) -> Option<u64> {
        Some(self.interval)
    }

    fn decide(&mut self, ctx: &ControlContext, commands: &mut [f32]) -> Result<()> {
        fill(ctx.info, commands, |world, i| {
            let [low, high] = ctx.info.actuators[i].range.unwrap_or([-1.0, 1.0]);
            let noise = rng::symmetric(ctx.seed, &[STREAM, world as u64, i as u64, ctx.tick]);
            0.5 * (low + high) + 0.5 * (high - low) * self.amplitude * noise
        });
        Ok(())
    }
}

/// Onda por motor: `centro + amplitud · sen(2π(frecuencia·t + fase))`.
struct Sine {
    frequency: f64,
    amplitude: Vec<f64>,
    center: Vec<f64>,
    phase: Vec<f64>,
    interval: u64,
}

impl Controller for Sine {
    fn interval(&self) -> Option<u64> {
        Some(self.interval)
    }

    fn decide(&mut self, ctx: &ControlContext, commands: &mut [f32]) -> Result<()> {
        fill(ctx.info, commands, |_, i| {
            let turns = self.frequency * ctx.tick as f64 * ctx.info.dt + at(&self.phase, i);
            at(&self.center, i) + at(&self.amplitude, i) * (TAU * turns).sin()
        });
        Ok(())
    }
}

fn fill(info: &RigidInfo, commands: &mut [f32], value: impl Fn(usize, usize) -> f64) {
    // Un modelo sin motores no tiene órdenes que repartir.
    for (world, row) in commands.chunks_exact_mut(info.actuators.len().max(1)).enumerate() {
        for (i, command) in row.iter_mut().enumerate() {
            *command = value(world, i) as f32;
        }
    }
}

fn ticks(seconds: f64, dt: f64) -> u64 {
    ((seconds / dt).round() as u64).max(1)
}

fn at(values: &[f64], i: usize) -> f64 {
    if values.is_empty() { 0.0 } else { values[i % values.len()] }
}
