use std::{
    path::Path,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use sim_core::{
    Channel, ControlContext, Controller, Kind, Param, ParamKind, Params, Readiness, RigidInfo, Spec,
};

use crate::{
    link::{Link, kind},
    nerves::Nerves,
    recording::{Recording, Turn},
};

/// Identificador del control que habla con un cerebro.
pub const BRAIN: &str = "cerebro";
/// Versión del protocolo que entiende el simulador.
const VERSION: i64 = 1;
/// Cuánto se espera a que el cerebro termine de guardarse.
const SAVING: Duration = Duration::from_secs(30);
/// Cuánto se demora el cierre para despedirse.
const FAREWELL: Duration = Duration::from_millis(200);

/// Un cerebro en otro programa, que siente el cuerpo y mueve sus motores.
pub fn brain() -> Kind<dyn Controller> {
    let spec = Spec {
        id: BRAIN.into(),
        name: "Cerebro".into(),
        help: "Otro programa siente el cuerpo y lo mueve, por turnos".into(),
        params: vec![
            Param::new("direccion", "Dirección", ParamKind::Text)
                .default("127.0.0.1:8765")
                .help("Equipo y puerto donde escucha el cerebro"),
            Param::new("nervios", "Nervios", ParamKind::File)
                .help("Archivo que une los nombres del cuerpo con los del cerebro"),
            Param::new("cada_ms", "Turno", ParamKind::POSITIVE)
                .default(20.0)
                .unit("ms")
                .help("Cada cuánto siente y decide. Múltiplo del tick"),
            Param::new("grabar", "Grabar", ParamKind::Switch)
                .default(true)
                .help("Guarda las órdenes con el estado, para repetirlas sin el cerebro"),
        ],
    };
    let build = |params: &Params, info: &RigidInfo| -> Result<Box<dyn Controller>> {
        ensure!(info.worlds == 1, "un cerebro mueve un solo cuerpo: use mundos = 1");
        let turn_ms = params.number("cada_ms");
        let recording = Recording {
            every: ticks(turn_ms, info.dt * 1e3)?,
            motors: info.actuators.len(),
            commands: Vec::new(),
        };
        Ok(Box::new(Brain {
            address: params.text("direccion").trim().to_owned(),
            nerves: Nerves::load(Path::new(params.text("nervios")), info)?,
            turn_ms,
            link: None,
            turn: Turn::Start,
            starts: false,
            lived: false,
            record: params.switch("grabar"),
            recording,
            waited: Duration::ZERO,
            usual_wait: 0.0,
            warning: None,
        }))
    };
    Kind::new(spec, build).expect("la descripción es válida")
}

/// Cuántos ticks dura un turno. Tiene que ser una cantidad entera.
fn ticks(turn_ms: f64, tick_ms: f64) -> Result<u64> {
    let exact = turn_ms / tick_ms;
    let whole = exact.round();
    if whole >= 1.0 && (exact - whole).abs() < 1e-6 * whole {
        return Ok(whole as u64);
    }
    let round = |n: f64| (n * tick_ms * 1e6).round() / 1e6;
    let (low, high) = (exact.floor(), exact.ceil());
    let options = match low {
        0.0 => round(high).to_string(),
        _ => format!("{} o {}", round(low), round(high)),
    };
    bail!("cada_ms = {turn_ms} no es múltiplo del tick de {} ms: use {options}", round(1.0));
}

/// Qué falta que conteste el cerebro.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Expects {
    Nothing,
    Manifest,
    Action,
}

/// Los dos programas avanzan por turnos y calculan a la vez: en cada uno, el cuerpo se
/// mueve con la respuesta a lo que sintió en el anterior.
struct Brain {
    address: String,
    nerves: Nerves,
    turn_ms: f64,
    link: Option<(Link, Expects)>,
    turn: Turn,
    /// La última pregunta es la primera de un intento.
    starts: bool,
    /// Ya vivió algún turno con este cuerpo, y no puede desandarlo.
    lived: bool,
    record: bool,
    recording: Recording,
    /// Lo que se lleva esperando en este turno.
    waited: Duration,
    /// Espera habitual por turno, en milisegundos.
    usual_wait: f64,
    warning: Option<String>,
}

impl Brain {
    /// Avanza la conversación hasta tener lo necesario para el próximo turno.
    fn converse(&mut self, timeout: Duration) -> Result<Readiness> {
        let start = Instant::now();
        if self.link.is_none() {
            let mut link = Link::connect(&self.address)?;
            link.send(&json!({ "tipo": "hola", "cliente": "simulador" }))?;
            self.link = Some((link, Expects::Manifest));
        }
        loop {
            let (link, expects) = self.link.as_mut().expect("se acaba de conectar");
            if *expects == Expects::Nothing {
                match &self.turn {
                    // Se cortó antes de la respuesta: se repite la pregunta.
                    Turn::Asked(senses) => {
                        link.send(&step(self.turn_ms, senses, self.starts))?;
                        *expects = Expects::Action;
                    }
                    _ => return Ok(Readiness::Ready),
                }
            }
            let Some(answer) = link.receive(timeout.saturating_sub(start.elapsed()))? else {
                return Ok(Readiness::Waiting);
            };
            match *expects {
                Expects::Manifest => {
                    ensure!(
                        kind(&answer) == "manifiesto" && answer["interfaz"] == "cerebro",
                        "lo que escucha en {} no es un cerebro",
                        self.address
                    );
                    self.warning = (answer["version"].as_i64() != Some(VERSION)).then(|| {
                        format!(
                            "usa la versión {} del protocolo y se esperaba la {VERSION}",
                            answer["version"]
                        )
                    });
                }
                _ => {
                    ensure!(
                        kind(&answer) == "accion",
                        "se esperaba una acción del cerebro y llegó «{}»",
                        kind(&answer)
                    );
                    // Después de reiniciar, la respuesta a lo anterior ya no sirve.
                    if let Turn::Asked(_) = self.turn {
                        self.turn = Turn::Answered(answer);
                    }
                }
            }
            *expects = Expects::Nothing;
        }
    }

    fn save_brain(&mut self, name: &str) -> Result<()> {
        // Primero termina el turno en curso, para que los dos queden en el mismo instante.
        ensure!(self.converse(SAVING)? == Readiness::Ready, "sigue ocupado");
        let (link, _) = self.link.as_mut().context("sin conexión")?;
        link.send(&json!({ "tipo": "guardar", "nombre": name }))?;
        link.receive(SAVING)?.context("tarda demasiado")?;
        Ok(())
    }
}

impl Drop for Brain {
    /// Recoge la respuesta pendiente antes de cortar, para que el cerebro no hable solo.
    fn drop(&mut self) {
        let Some((mut link, expects)) = self.link.take() else { return };
        if expects == Expects::Nothing || matches!(link.receive(FAREWELL), Ok(Some(_))) {
            let _ = link.send(&json!({ "tipo": "adios" })).and_then(|()| link.receive(FAREWELL));
        }
    }
}

/// `starts` avisa de que el cuerpo volvió al principio, para quien lo necesite saber.
fn step(turn_ms: f64, senses: &Value, starts: bool) -> Value {
    // Hay cerebros que solo aceptan un número entero de milisegundos.
    let dt: Value = match turn_ms.fract() {
        0.0 => (turn_ms as u64).into(),
        _ => turn_ms.into(),
    };
    let mut step = json!({ "tipo": "paso", "dt_ms": dt, "obs": senses });
    if starts {
        step["empieza"] = true.into();
    }
    step
}

impl Controller for Brain {
    fn reads(&self) -> &[Channel] {
        self.nerves.channels()
    }

    fn interval(&self) -> Option<u64> {
        Some(self.recording.every)
    }

    fn wait(&mut self, _: u64, timeout: Duration) -> Result<Readiness> {
        let start = Instant::now();
        let ready = self.converse(timeout);
        self.waited += start.elapsed();
        if ready.is_err() {
            // El próximo intento empieza con otra conexión.
            self.link = None;
        }
        ready
    }

    fn decide(&mut self, ctx: &ControlContext, commands: &mut [f32]) -> Result<()> {
        let (link, expects) = self.link.as_mut().context("sin conexión con el cerebro")?;
        match &self.turn {
            // El primer turno todavía no tiene respuesta: los motores quedan en cero.
            Turn::Start => {}
            Turn::Answered(action) => self.nerves.act(action, commands)?,
            Turn::Asked(_) => bail!("falta la respuesta del cerebro"),
        }
        let starts = self.turn == Turn::Start;
        let senses = self.nerves.sense(ctx.inputs)?;
        if let Err(error) = link.send(&step(self.turn_ms, &senses, starts)) {
            self.link = None;
            return Err(error);
        }
        *expects = Expects::Action;
        self.turn = Turn::Asked(senses);
        self.starts = starts;
        self.lived = true;
        if self.record {
            self.recording.commands.extend_from_slice(commands);
        }
        let waited = std::mem::take(&mut self.waited).as_secs_f64() * 1e3;
        // El primer turno incluye la conexión.
        if ctx.tick > 0 {
            self.usual_wait += 0.1 * (waited - self.usual_wait);
        }
        Ok(())
    }

    /// Reinicia el cuerpo. El cerebro sigue con lo que vivió.
    fn reset(&mut self) {
        self.turn = Turn::Start;
        self.recording.commands.clear();
    }

    /// Lo que respondió era para el intento anterior.
    fn restart(&mut self, _: usize) {
        self.turn = Turn::Start;
    }

    fn save(&self) -> Vec<u8> {
        self.recording.encode(&self.turn, self.starts)
    }

    fn restore(&mut self, state: &[u8]) -> Result<()> {
        ensure!(
            !self.lived,
            "un cerebro en marcha no puede volver atrás. Abra el estado aparte, con el cerebro \
             que se guardó con él, o repita la grabación"
        );
        let (mut recording, turn, starts) = Recording::decode(state)?;
        ensure!(
            (recording.every, recording.motors) == (self.recording.every, self.recording.motors),
            "el estado es de otro cuerpo, o de turnos de otra duración"
        );
        if !self.record {
            recording.commands.clear();
        }
        (self.recording, self.turn, self.starts) = (recording, turn, starts);
        Ok(())
    }

    fn checkpoint(&mut self, name: &str) -> Option<String> {
        if self.link.is_none() || !self.lived {
            return None;
        }
        // El nombre viaja a otro programa, que lo usará para un archivo.
        let safe = |c: char| if c.is_ascii_alphanumeric() || c == '_' { c } else { '-' };
        let name: Vec<char> = name.chars().map(safe).collect();
        let name: String = name[name.len().saturating_sub(64)..].iter().collect();
        Some(match self.save_brain(&name) {
            Ok(()) => format!("El cerebro se guardó como «{name}»"),
            Err(error) => {
                self.link = None;
                format!("El cerebro no se guardó: {error:#}")
            }
        })
    }

    fn status(&self) -> Option<String> {
        let state = if self.link.is_none() {
            "Cerebro sin conectar. Se conecta al avanzar".to_owned()
        } else if self.waited > Duration::from_secs(1) {
            format!("Esperando al cerebro desde hace {} s", self.waited.as_secs())
        } else if self.usual_wait >= 1.0 {
            format!("Cerebro conectado. Se lo espera {:.0} ms por turno", self.usual_wait)
        } else {
            "Cerebro conectado y al día".to_owned()
        };
        Some(match &self.warning {
            Some(warning) => format!("{state}. Atención: {warning}"),
            None => state,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::ticks;

    #[test]
    fn a_turn_is_a_whole_number_of_ticks() {
        assert_eq!(ticks(20.0, 2.0).unwrap(), 10);
        assert_eq!(ticks(20.0, 0.1).unwrap(), 200);
        assert_eq!(ticks(5.0, 0.005 * 1e3).unwrap(), 1);
        let error = ticks(20.0, 3.0).unwrap_err().to_string();
        assert!(error.contains("tick de 3 ms: use 18 o 21"), "{error}");
        assert!(ticks(1.0, 5.0).unwrap_err().to_string().ends_with("use 5"));
    }
}
