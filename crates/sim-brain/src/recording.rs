use std::{path::Path, time::Duration};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sim_core::{
    ControlContext, Controller, Kind, Param, ParamKind, Params, Readiness, Snapshot, Spec,
};

use crate::BRAIN;

/// Identificador del control que repite una sesión.
pub const RECORDING: &str = "grabacion";
const FORMAT: u32 = 1;

/// En qué punto de la conversación está un cerebro.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Turn {
    #[serde(rename = "inicio")]
    Start,
    /// Se le contó esto y falta su respuesta.
    #[serde(rename = "pregunta")]
    Asked(Value),
    /// Respondió esto, y se aplica en el próximo turno.
    #[serde(rename = "respuesta")]
    Answered(Value),
}

/// Las órdenes que recibieron los motores, turno por turno.
#[derive(Clone, Debug, PartialEq)]
pub struct Recording {
    /// Ticks que dura un turno.
    pub every: u64,
    pub motors: usize,
    pub commands: Vec<f32>,
}

/// Primera línea del estado de un cerebro. Las órdenes van detrás, en binario.
#[derive(Serialize, Deserialize)]
struct Head {
    formato: u32,
    cada: u64,
    motores: usize,
    turno: Turn,
    /// La pregunta en curso es la primera de un intento.
    #[serde(default)]
    empieza: bool,
}

impl Recording {
    pub fn encode(&self, turn: &Turn, starts: bool) -> Vec<u8> {
        let head = Head {
            formato: FORMAT,
            cada: self.every,
            motores: self.motors,
            turno: turn.clone(),
            empieza: starts,
        };
        let mut bytes = serde_json::to_vec(&head).expect("el encabezado siempre es válido");
        bytes.push(b'\n');
        bytes.extend(self.commands.iter().flat_map(|command| command.to_le_bytes()));
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Result<(Self, Turn, bool)> {
        let end = bytes.iter().position(|byte| *byte == b'\n').context("grabación truncada")?;
        let head: Head = serde_json::from_slice(&bytes[..end]).context("grabación ilegible")?;
        ensure!(head.formato == FORMAT, "grabación de formato {} no soportado", head.formato);
        ensure!(head.cada > 0, "grabación ilegible");
        let (commands, rest) = bytes[end + 1..].as_chunks();
        ensure!(
            rest.is_empty() && commands.len().is_multiple_of(head.motores.max(1)),
            "grabación truncada"
        );
        let commands = commands.iter().map(|bytes| f32::from_le_bytes(*bytes)).collect();
        Ok((Self { every: head.cada, motors: head.motores, commands }, head.turno, head.empieza))
    }

    fn turns(&self) -> u64 {
        (self.commands.len() / self.motors.max(1)) as u64
    }
}

/// Si los estados de un experimento con este control se pueden repetir sin el cerebro.
pub fn is_recorded(control: &str, values: &Params) -> bool {
    control == BRAIN && values.get("grabar").is_some() && values.switch("grabar")
}

/// Repite lo que un cerebro ordenó en una sesión guardada, sin él.
pub fn replay() -> Kind<dyn Controller> {
    let spec = Spec {
        id: RECORDING.into(),
        name: "Grabación".into(),
        help: "Repite las órdenes que un cerebro dio en una sesión guardada".into(),
        params: vec![
            Param::new("archivo", "Estado", ParamKind::File)
                .help("El estado guardado con la sesión del cerebro"),
        ],
    };
    let build = |params: &Params, info: &sim_core::RigidInfo| -> Result<Box<dyn Controller>> {
        let path = Path::new(params.text("archivo"));
        let snapshot = Snapshot::read(path)?;
        let of = || format!("en {}", path.display());
        let state =
            snapshot.section("control").context("no viene de un cerebro").with_context(of)?;
        let (recording, ..) = Recording::decode(state).with_context(of)?;
        ensure!(
            recording.turns() > 0,
            "{} no tiene órdenes grabadas: hace falta grabar = true",
            path.display()
        );
        ensure!(
            recording.motors == info.actuators.len(),
            "la grabación es de un cuerpo con {} motores y este tiene {}",
            recording.motors,
            info.actuators.len()
        );
        ensure!(
            snapshot.dt == info.dt,
            "la grabación usa un tick de {} ms y este experimento, de {} ms",
            snapshot.dt * 1e3,
            info.dt * 1e3
        );
        let seconds = (recording.turns() * recording.every) as f64 * info.dt;
        Ok(Box::new(Replay { recording, seconds }))
    };
    Kind::new(spec, build).expect("la descripción es válida")
}

struct Replay {
    recording: Recording,
    seconds: f64,
}

impl Controller for Replay {
    fn interval(&self) -> Option<u64> {
        Some(self.recording.every)
    }

    fn wait(&mut self, tick: u64, _: Duration) -> Result<Readiness> {
        let left = tick / self.recording.every < self.recording.turns();
        Ok(if left { Readiness::Ready } else { Readiness::Finished })
    }

    /// Todos los mundos reciben las mismas órdenes.
    fn decide(&mut self, ctx: &ControlContext, commands: &mut [f32]) -> Result<()> {
        let Recording { every, motors, commands: recorded } = &self.recording;
        let turn = (ctx.tick / every) as usize;
        for world in commands.chunks_exact_mut(*motors) {
            world.copy_from_slice(&recorded[turn * motors..][..*motors]);
        }
        Ok(())
    }

    fn status(&self) -> Option<String> {
        Some(format!("Repite una grabación de {:.0} s", self.seconds).replace('.', ","))
    }
}
