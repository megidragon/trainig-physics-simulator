//! Ajustes propios de cada equipo, que no se versionan.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

/// Archivo que se busca en la carpeta desde la que se ejecuta el simulador.
pub const LOCAL_FILE: &str = "simulador.local.toml";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Local {
    /// Porcentaje máximo de CPU para todo el proceso.
    cpu_maximo: f64,
}

impl Default for Local {
    fn default() -> Self {
        Self { cpu_maximo: 100.0 }
    }
}

/// Uso de CPU permitido al proceso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuBudget {
    /// Hilos que puede usar este proceso.
    pub allowed: usize,
    /// Hilos del equipo.
    pub total: usize,
}

/// Aplica los ajustes locales de `folder`, si existen.
///
/// Limita los procesadores en los que puede correr el proceso, no solo la cantidad de
/// hilos: así el tope se cumple aunque haya varios experimentos a la vez. Debe llamarse
/// al principio de `main`, porque los hilos ya creados no heredan el cambio.
pub fn apply_local_settings(folder: &Path) -> Result<CpuBudget> {
    let path = folder.join(LOCAL_FILE);
    let local: Local = match std::fs::read_to_string(&path) {
        Ok(text) => toml::from_str(&text).with_context(|| format!("en {}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Local::default(),
        Err(e) => return Err(e).with_context(|| format!("no se pudo leer {}", path.display())),
    };
    ensure!(
        local.cpu_maximo > 0.0 && local.cpu_maximo <= 100.0,
        "cpu_maximo debe estar entre 1 y 100"
    );
    limit(local.cpu_maximo)
}

#[cfg(target_os = "linux")]
fn limit(percent: f64) -> Result<CpuBudget> {
    // SAFETY: `cpu_set_t` es un mapa de bits plano, válido en cero, y se pasa su tamaño real.
    unsafe {
        let total = libc::sysconf(libc::_SC_NPROCESSORS_ONLN).max(1) as usize;
        let mut current: libc::cpu_set_t = std::mem::zeroed();
        let size = std::mem::size_of::<libc::cpu_set_t>();
        ensure!(
            libc::sched_getaffinity(0, size, &mut current) == 0,
            "no se pudo consultar la afinidad de CPU: {}",
            std::io::Error::last_os_error()
        );
        let mut cpus: Vec<usize> =
            (0..libc::CPU_SETSIZE as usize).filter(|&c| libc::CPU_ISSET(c, &current)).collect();
        let quota = ((total as f64 * percent / 100.0).floor() as usize).max(1);
        if quota < cpus.len() {
            // Primero un hilo por núcleo físico: rinde más que dos hilos en el mismo núcleo.
            cpus.sort_by_key(|&c| (sibling_rank(c), c));
            cpus.truncate(quota);
            let mut chosen: libc::cpu_set_t = std::mem::zeroed();
            for &c in &cpus {
                libc::CPU_SET(c, &mut chosen);
            }
            ensure!(
                libc::sched_setaffinity(0, size, &chosen) == 0,
                "no se pudo limitar el uso de CPU: {}",
                std::io::Error::last_os_error()
            );
        }
        Ok(CpuBudget { allowed: cpus.len(), total })
    }
}

/// Posición del procesador lógico dentro de su núcleo físico.
#[cfg(target_os = "linux")]
fn sibling_rank(cpu: usize) -> usize {
    let path = format!("/sys/devices/system/cpu/cpu{cpu}/topology/thread_siblings_list");
    let first = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| text.trim().split([',', '-']).next()?.parse().ok());
    first.map_or(0, |first: usize| cpu.saturating_sub(first))
}

#[cfg(not(target_os = "linux"))]
fn limit(percent: f64) -> Result<CpuBudget> {
    ensure!(percent >= 100.0, "cpu_maximo solo está disponible en Linux");
    let total = std::thread::available_parallelism()?.get();
    Ok(CpuBudget { allowed: total, total })
}
