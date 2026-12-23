//! Ejecuta experimentos sin visor, tan rápido como permita el equipo.

use std::{path::PathBuf, time::Instant};

use anyhow::{Context, Result, bail};
use sim_core::WorldView;
use sim_lab::{Catalog, Experiment, StateStore, machine, open_state};

const HELP: &str = "\
Uso: simulador-cli <experimento.toml | estado.simestado> [opciones]

  --segundos N    tiempo simulado (por defecto, 10)
  --ticks N       cantidad de ticks, en lugar de --segundos
  --mundos N      reemplaza la cantidad de mundos del experimento
  --semilla N     reemplaza la semilla del experimento
  --guardar NOMBRE  guarda el estado final en la carpeta estados/";

fn main() -> Result<()> {
    let budget = machine::apply_local_settings(".".as_ref())?;
    let mut args = std::env::args().skip(1);
    let (mut source, mut seconds, mut ticks) = (None, 10.0, None);
    let (mut worlds, mut seed, mut save) = (None, None, None);
    while let Some(arg) = args.next() {
        let mut value = || args.next().with_context(|| format!("falta el valor de {arg}"));
        match arg.as_str() {
            "-h" | "--help" | "--ayuda" => {
                println!("{HELP}");
                return Ok(());
            }
            "--segundos" => seconds = value()?.parse::<f64>().context("--segundos")?,
            "--ticks" => ticks = Some(value()?.parse::<u64>().context("--ticks")?),
            "--mundos" => worlds = Some(value()?.parse::<usize>().context("--mundos")?),
            "--semilla" => seed = Some(value()?.parse::<u64>().context("--semilla")?),
            "--guardar" => save = Some(value()?),
            other if other.starts_with('-') => bail!("opción desconocida: {other}\n\n{HELP}"),
            _ if source.is_none() => source = Some(PathBuf::from(&arg)),
            other => bail!("argumento de más: {other}\n\n{HELP}"),
        }
    }
    let Some(source) = source else { bail!("{HELP}") };

    let catalog = Catalog::builtin();
    let (experiment, mut simulation) = if source.extension().is_some_and(|e| e == "simestado") {
        if worlds.is_some() || seed.is_some() {
            bail!("un estado guardado ya fija los mundos y la semilla");
        }
        open_state(&source, &catalog)?
    } else {
        let mut experiment = Experiment::load(&source, &catalog)?;
        experiment.mundos = worlds.unwrap_or(experiment.mundos);
        experiment.semilla = seed.unwrap_or(experiment.semilla);
        let simulation = experiment.build(&catalog)?;
        (experiment, simulation)
    };

    let (dt, count) = (simulation.info().dt, simulation.info().worlds);
    let total = ticks.unwrap_or((seconds / dt).round().max(0.0) as u64);
    println!(
        "{}: {count} mundos, tick de {} ms, {} de {} hilos",
        experiment.nombre,
        dt * 1e3,
        budget.allowed,
        budget.total
    );
    let first = simulation.tick();
    let start = Instant::now();
    while simulation.tick() < first + total {
        simulation.advance((first + total - simulation.tick()).min(1000) as u32)?;
    }
    let elapsed = start.elapsed().as_secs_f64();

    let mut view = WorldView::default();
    simulation.view(0, &mut view);
    println!("tick {} ({:.2} s simulados) en {elapsed:.2} s", simulation.tick(), simulation.time());
    if total > 0 {
        println!(
            "velocidad: {:.1}x, {:.0} pasos/s sumando los mundos",
            total as f64 * dt / elapsed,
            total as f64 * count as f64 / elapsed
        );
    }
    println!(
        "mundo 0: centro de masa ({:.4}, {:.4}, {:.4}) m, energía {:.4} J",
        view.com[0],
        view.com[1],
        view.com[2],
        view.potential_energy + view.kinetic_energy
    );
    if count > 1 {
        let mut heights = Vec::with_capacity(count);
        for world in 0..count {
            simulation.view(world, &mut view);
            heights.push(view.com[2]);
        }
        let low = heights.iter().copied().fold(f64::INFINITY, f64::min);
        println!(
            "altura en todos los mundos: media {:.3} m, mínima {low:.3} m",
            heights.iter().sum::<f64>() / count as f64
        );
    }
    match simulation.unstable_worlds() {
        0 => {}
        n => println!("ATENCIÓN: {n} mundos dieron valores inválidos"),
    }
    if let Some(name) = save {
        println!(
            "guardado en {}",
            StateStore::new("estados").save(&name, &experiment, &simulation)?.display()
        );
    }
    Ok(())
}
