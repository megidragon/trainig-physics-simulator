//! Ejecuta experimentos sin visor, tan rápido como permita el equipo.

use std::{
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use sim_core::{Attempts, NamedMeasure, RigidInfo, Simulation, Tally, WorldView};
use sim_lab::{
    Broadcast, Catalog, Experiment, Library, Module, StateStore, check_module, machine,
    open_recording, open_state,
};

const HELP: &str = "\
Uso: simulador-cli <experimento.toml | estado.simestado | autor/modulo:experimento> [opciones]
     simulador-cli modulo <instalar | comprobar | lista | quitar>

  --segundos N    tiempo simulado (por defecto, 10)
  --ticks N       cantidad de ticks, en lugar de --segundos
  --intentos N    hasta terminar N intentos, si la tarea se repite
  --mundos N      reemplaza la cantidad de mundos del experimento
  --semilla N     reemplaza la semilla del experimento
  --direccion EQUIPO:PUERTO  donde escucha el cerebro, en lugar de la del experimento
  --guardar NOMBRE  guarda el estado final en la carpeta estados/
  --en-vivo NOMBRE  deja verla en el panel mientras dura, con ese nombre
  --canales       muestra lo que se puede sentir y mover, sin simular
  --repetir       repite la sesión de un cerebro desde el principio, sin él.
                  Sin --segundos ni --ticks, hasta el final

Módulos, con cuerpos y experimentos de otras personas:

  modulo instalar <carpeta | archivo.zip | dirección de GitHub>
  modulo comprobar <carpeta>   lo prueba entero, sin instalarlo
  modulo lista
  modulo quitar <autor/modulo>";

/// Donde están los módulos instalados.
const MODULES: &str = "modulos";
/// Donde el panel busca lo que se puede mirar.
const LIVE: &str = "en-vivo";

fn main() -> Result<()> {
    let budget = machine::apply_local_settings(".".as_ref())?;
    let mut args = std::env::args().skip(1).peekable();
    let mut catalog = Catalog::builtin();
    let (library, problems) = Library::open(MODULES);
    for problem in problems {
        eprintln!("Ignorado, {problem}");
    }
    catalog.set_library(library);
    if args.next_if_eq("modulo").is_some() {
        return modules(&args.collect::<Vec<_>>(), &catalog);
    }
    let (mut source, mut seconds, mut ticks) = (None, None, None);
    let (mut attempts, mut worlds, mut seed, mut save) = (None, None, None, None);
    let (mut address, mut live) = (None, None);
    let (mut repeat, mut channels) = (false, false);
    while let Some(arg) = args.next() {
        let mut value = || args.next().with_context(|| format!("falta el valor de {arg}"));
        match arg.as_str() {
            "-h" | "--help" | "--ayuda" => {
                println!("{HELP}");
                return Ok(());
            }
            "--segundos" => seconds = Some(value()?.parse::<f64>().context("--segundos")?),
            "--ticks" => ticks = Some(value()?.parse::<u64>().context("--ticks")?),
            "--intentos" => attempts = Some(value()?.parse::<u64>().context("--intentos")?),
            "--mundos" => worlds = Some(value()?.parse::<usize>().context("--mundos")?),
            "--semilla" => seed = Some(value()?.parse::<u64>().context("--semilla")?),
            "--direccion" => address = Some(value()?),
            "--guardar" => save = Some(value()?),
            "--en-vivo" => live = Some(value()?),
            "--repetir" => repeat = true,
            "--canales" => channels = true,
            other if other.starts_with('-') => bail!("opción desconocida: {other}\n\n{HELP}"),
            _ if source.is_none() => source = Some(PathBuf::from(&arg)),
            other => bail!("argumento de más: {other}\n\n{HELP}"),
        }
    }
    let Some(source) = source else { bail!("{HELP}") };

    let source = match source.to_str().and_then(|text| catalog.library().experiment(text)) {
        Some(found) if !source.exists() => found?,
        _ => source,
    };

    let (experiment, mut simulation) = if source.extension().is_some_and(|e| e == "simestado") {
        if worlds.is_some() || seed.is_some() || address.is_some() {
            bail!("un estado guardado ya fija los mundos, la semilla y la dirección");
        }
        if repeat { open_recording(&source, &catalog)? } else { open_state(&source, &catalog)? }
    } else if repeat {
        bail!("--repetir necesita un estado guardado de una sesión con un cerebro");
    } else {
        let mut experiment = Experiment::load(&source, &catalog)?;
        experiment.mundos = worlds.unwrap_or(experiment.mundos);
        experiment.semilla = seed.unwrap_or(experiment.semilla);
        if let Some(address) = address {
            ensure!(experiment.has_brain(), "{} no usa un cerebro", experiment.nombre);
            experiment.control.valores.set("direccion", address.as_str());
        }
        if channels {
            // Sirve para escribir los nervios, así que no puede necesitarlos.
            experiment.control = Default::default();
        }
        let simulation = experiment.build(&catalog)?;
        (experiment, simulation)
    };

    if channels {
        print_channels(simulation.info());
        return Ok(());
    }

    let (dt, count) = (simulation.info().dt, simulation.info().worlds);
    let total = match (ticks, seconds) {
        (Some(ticks), _) => ticks,
        (None, None) if repeat || attempts.is_some() => u64::MAX,
        (None, seconds) => (seconds.unwrap_or(10.0) / dt).round().max(0.0) as u64,
    };
    println!(
        "{}: {count} {}, tick de {} ms, {} de {} hilos",
        experiment.nombre,
        if count == 1 { "mundo" } else { "mundos" },
        dt * 1e3,
        budget.allowed,
        budget.total
    );
    let tally = |simulation: &Simulation| simulation.attempts().map(Attempts::tally);
    if attempts.is_some() && tally(&simulation).is_none() {
        bail!("{} no repite intentos: le falta la sección [intentos]", experiment.nombre);
    }
    let first = simulation.tick();
    let start = Instant::now();
    let mut told = tally(&simulation).map_or(0, |tally| tally.finished);
    let live = live.map(|name| Broadcast::new(LIVE.as_ref(), &name, &experiment));
    let mut live = live.transpose().context("--en-vivo")?;
    let mut outcome = Ok(());
    while simulation.tick() - first < total && !simulation.finished() {
        let done = tally(&simulation).unwrap_or_default();
        if attempts.is_some_and(|attempts| done.finished >= attempts) {
            break;
        }
        // Aprender lleva horas: cada tanto se cuenta cómo va.
        if done.finished / 10 > told / 10 {
            told = done.finished;
            println!("{}", describe(done));
        }
        let ticks = (total - (simulation.tick() - first)).min(1000) as u32;
        let budget = if live.is_some() { Broadcast::PERIOD } else { Duration::MAX };
        // Un cerebro puede cortarse a mitad de camino. Lo hecho hasta ahí se conserva.
        if let Err(error) = simulation.run(ticks, budget) {
            outcome = Err(error);
            break;
        }
        // Que no se pueda ver no es motivo para perder la simulación.
        if let Some(Err(error)) = live.as_mut().map(|live| live.show(&mut simulation)) {
            eprintln!("Ya no se ve en vivo: {error:#}");
            live = None;
        }
    }
    let elapsed = start.elapsed().as_secs_f64();
    let total = simulation.tick() - first;
    if let Some(status) = simulation.control_status() {
        println!("{status}");
    }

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
    let measured = simulation.measure()?;
    let named = &simulation.info().measures;
    for (i, NamedMeasure { measure, .. }) in named.iter().enumerate() {
        let values = measured.iter().skip(i).step_by(named.len());
        if measure.flag {
            let done = values.filter(|value| **value > 0.0).count();
            println!("{}: en {done} de {count}", measure.name);
        } else {
            let mean = values.sum::<f32>() / count as f32;
            println!(
                "{}: {mean:.3} {}{}",
                measure.name,
                measure.unit,
                if count > 1 { " de media" } else { "" }
            );
        }
    }
    if let Some(tally) = tally(&simulation) {
        println!("{}", describe(tally));
    }
    match simulation.unstable_worlds() {
        0 => {}
        n => println!("ATENCIÓN: {n} mundos dieron valores inválidos"),
    }
    if let Some(name) = save {
        let saved = StateStore::new("estados").save(&name, &experiment, &mut simulation)?;
        println!("guardado en {}", saved.path.display());
        if let Some(note) = saved.note {
            println!("{note}");
        }
    }
    outcome
}

fn modules(args: &[String], catalog: &Catalog) -> Result<()> {
    let library = catalog.library();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["lista"] => {
            for module in library.modules() {
                println!("{}\n  {}", module.name, module.summary().join("\n  "));
            }
            if library.modules().is_empty() {
                println!("No hay módulos instalados");
            }
        }
        ["instalar", source] => {
            let candidate = library.fetch(source)?;
            println!("{}\n  {}", candidate.module.name, candidate.module.summary().join("\n  "));
            if let Some(old) = candidate.replaces {
                println!("  Reemplaza a la versión {old} instalada");
            }
            print!("¿Instalarlo? [s/N] ");
            std::io::stdout().flush()?;
            let mut answer = String::new();
            std::io::stdin().read_line(&mut answer)?;
            if !matches!(answer.trim().to_lowercase().as_str(), "s" | "si" | "sí") {
                println!("No se instaló");
                return Ok(());
            }
            let id = candidate.module.id.clone();
            candidate.install()?;
            println!("Instalado en {MODULES}/{id}");
        }
        ["comprobar", folder] => {
            let module = Module::load(folder.as_ref())?;
            println!("{}\n  {}", module.name, module.summary().join("\n  "));
            let problems = check_module(&module, catalog);
            for problem in &problems {
                println!("ERROR en {problem}");
            }
            if !problems.is_empty() {
                bail!("{} piezas con errores", problems.len());
            }
            println!("Todo en orden");
        }
        ["quitar", id] => {
            library.remove(id)?;
            println!("Se quitó {id}");
        }
        _ => bail!("{HELP}"),
    }
    Ok(())
}

fn describe(tally: Tally) -> String {
    let Tally { finished, achieved, recent, recent_achieved } = tally;
    let mut text = format!("intentos: {finished} terminados, {achieved} logrados");
    if finished > recent as u64 {
        text += &format!(". De los últimos {recent}, {recent_achieved}");
    }
    text
}

fn print_channels(info: &RigidInfo) {
    println!("Se puede sentir (canal, cantidad de valores, unidad):");
    for channel in info.channels() {
        println!("  {}  {}  {}", channel.name, channel.channel.len, channel.unit);
    }
    println!("\nSe puede mover (motor, orden mínima y máxima):");
    for actuator in &info.actuators {
        match actuator.range {
            Some([low, high]) => println!("  motor/{}  {low} a {high}", actuator.name),
            None => println!("  motor/{}  sin límite", actuator.name),
        }
    }
}
