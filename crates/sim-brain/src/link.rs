use std::{
    io::{ErrorKind, Read, Write},
    net::{IpAddr, TcpStream, ToSocketAddrs},
    time::{Duration, Instant},
};

use anyhow::{Context, Error, Result, anyhow, bail, ensure};
use serde_json::Value;

const CONNECT: Duration = Duration::from_secs(2);
const WRITE: Duration = Duration::from_secs(10);
/// Una respuesta más larga es un error del otro lado.
const LONGEST: usize = 64 << 20;

/// Una conversación con el cerebro: un objeto JSON por línea y una respuesta por pedido.
#[derive(Debug)]
pub struct Link {
    stream: TcpStream,
    /// Lo que llegó de una línea sin terminar.
    partial: Vec<u8>,
}

/// Si una dirección lleva a este mismo equipo, sin preguntarle a nadie por su nombre.
pub fn is_local(address: &str) -> bool {
    let Some((host, _)) = address.trim().rsplit_once(':') else { return false };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

impl Link {
    pub fn connect(address: &str) -> Result<Self> {
        let places = address
            .to_socket_addrs()
            .with_context(|| format!("«{address}» no es una dirección como 127.0.0.1:8765"))?;
        let mut last = None;
        for place in places {
            match TcpStream::connect_timeout(&place, CONNECT) {
                Ok(stream) => {
                    stream.set_nodelay(true)?;
                    stream.set_write_timeout(Some(WRITE))?;
                    return Ok(Self { stream, partial: Vec::new() });
                }
                Err(error) => last = Some(error),
            }
        }
        match last {
            Some(error) => Err(error).with_context(|| {
                format!("no se pudo conectar con el cerebro en {address} (¿está en marcha?)")
            }),
            None => bail!("«{address}» no lleva a ningún equipo"),
        }
    }

    pub fn send(&mut self, message: &Value) -> Result<()> {
        let mut line = serde_json::to_vec(message)?;
        line.push(b'\n');
        self.stream.write_all(&line).map_err(lost)
    }

    /// Espera la respuesta hasta `timeout`. Lo que haya llegado a medias se conserva.
    pub fn receive(&mut self, timeout: Duration) -> Result<Option<Value>> {
        let deadline = Instant::now().checked_add(timeout);
        let mut chunk = [0; 16 << 10];
        loop {
            // El sistema no admite una espera de cero, y sin límite no se podría cancelar.
            let left = deadline.map_or(CONNECT, |d| d.saturating_duration_since(Instant::now()));
            self.stream.set_read_timeout(Some(left.max(Duration::from_millis(1))))?;
            let count = match self.stream.read(&mut chunk) {
                Ok(0) => bail!("el cerebro cerró la conexión"),
                Ok(count) => count,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    match deadline {
                        Some(deadline) if Instant::now() >= deadline => return Ok(None),
                        _ => continue,
                    }
                }
                Err(e) => return Err(lost(e)),
            };
            let Some(end) = chunk[..count].iter().position(|byte| *byte == b'\n') else {
                self.partial.extend_from_slice(&chunk[..count]);
                ensure!(self.partial.len() < LONGEST, "el cerebro envió una línea interminable");
                continue;
            };
            ensure!(end + 1 == count, "el cerebro envió más de una respuesta por pedido");
            let mut line = std::mem::take(&mut self.partial);
            line.extend_from_slice(&chunk[..end]);
            let answer: Value =
                serde_json::from_slice(&line).context("la respuesta del cerebro no es JSON")?;
            if kind(&answer) == "error" {
                bail!("el cerebro respondió: {}", answer["mensaje"].as_str().unwrap_or("error"));
            }
            return Ok(Some(answer));
        }
    }
}

/// Un cerebro que se cierra se nota de varias formas, según el sistema y el momento: todas dicen lo mismo.
fn lost(error: std::io::Error) -> Error {
    match error.kind() {
        ErrorKind::BrokenPipe | ErrorKind::ConnectionAborted | ErrorKind::ConnectionReset => {
            anyhow!("el cerebro cerró la conexión")
        }
        _ => Error::new(error).context("se cortó la conexión con el cerebro"),
    }
}

/// El campo `tipo` de un mensaje.
pub fn kind(message: &Value) -> &str {
    message["tipo"].as_str().unwrap_or_default()
}
