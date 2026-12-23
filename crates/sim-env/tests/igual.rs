//! El entrenador mueve los mundos igual que el simulador.

use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use sim_core::{Channel, ControlContext, Controller, Kind, Spec, rng};
use sim_env::Environment;
use sim_lab::{AddedConfig, Catalog, Surroundings, list_experiments};

const WORLDS: usize = 3;
const STEPS: u64 = 60;
const TICKS: u32 = 4;
/// Pasos de cada episodio en el experimento que repite la tarea.
const LIMIT: u64 = 13;

/// Órdenes distintas en cada paso, mundo y motor.
fn order(step: u64, commands: &mut [f32]) {
    for (i, command) in commands.iter_mut().enumerate() {
        *command = rng::symmetric(3, &[step, i as u64]) as f32;
    }
}

struct Log {
    reads: Vec<Channel>,
    sensed: Arc<Mutex<Vec<f32>>>,
}

impl Controller for Log {
    fn reads(&self) -> &[Channel] {
        &self.reads
    }

    fn interval(&self) -> Option<u64> {
        Some(TICKS.into())
    }

    fn decide(&mut self, ctx: &ControlContext, commands: &mut [f32]) -> anyhow::Result<()> {
        self.sensed.lock().unwrap().extend(ctx.inputs);
        order(ctx.tick / u64::from(TICKS), commands);
        Ok(())
    }
}

/// Con todos los experimentos incluidos, también al volver a empezar. Bit a bit.
#[test]
fn moves_like_the_simulator() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../experimentos");
    let mut repeated = 0;
    let included = list_experiments(&folder, &Catalog::builtin()).unwrap();
    let mut experiments: Vec<_> = included.into_iter().map(Result::unwrap).collect();
    // Y una escena con dos modelos.
    let mut scene = experiments.iter().find(|e| !e.capas.is_empty()).unwrap().clone();
    scene.nombre = "Escena combinada".into();
    scene.agrega.push(AddedConfig {
        modelo: folder.join("../modelos/pendulo.xml"),
        nombre: Some("otro".into()),
        posicion: [0.0, 5.0, 0.0],
        entorno: Some(Surroundings::Ignore),
    });
    experiments.push(scene);
    for mut e in experiments {
        (e.mundos, e.semilla) = (WORLDS, 9);
        e.control = Default::default();
        let mut limit = u64::MAX;
        let dt = e.compile().unwrap().timestep();
        if let Some(attempts) = &mut e.intentos {
            limit = LIMIT;
            repeated += 1;
            attempts.segundos = (LIMIT * u64::from(TICKS)) as f64 * dt;
        }

        let sensed = Arc::<Mutex<Vec<f32>>>::default();
        let log = sensed.clone();
        let spec = Spec { id: "anotar".into(), name: "".into(), help: "".into(), params: vec![] };
        let kind = Kind::<dyn Controller>::new(spec, move |_, info| {
            let physical = info.channels().into_iter().filter(|c| !c.name.starts_with("medida/"));
            let reads = physical.map(|c| c.channel).collect();
            Ok(Box::new(Log { reads, sensed: log.clone() }))
        });
        let mut catalog = Catalog::builtin();
        catalog.add_control(kind.unwrap()).unwrap();
        let mut driven = e.clone();
        driven.control.tipo = "anotar".into();
        let mut simulation = driven.build(&catalog).unwrap();
        simulation.advance(STEPS as u32 * TICKS).unwrap();

        let names: Vec<_> = simulation.info().channels().into_iter().map(|c| c.name).collect();
        let names: Vec<_> = names.into_iter().filter(|n| !n.starts_with("medida/")).collect();
        let name = e.nombre.clone();
        let mut env =
            Environment::new(e, &Catalog::builtin(), &names, TICKS, limit, None, None).unwrap();
        let mut seen = env.observe().unwrap();
        let mut commands = vec![0.0; WORLDS * env.info().actuators.len()];
        for step in 0..STEPS {
            order(step, &mut commands);
            env.advance(&commands).unwrap();
            env.finish(vec![0.0; WORLDS], vec![false; WORLDS]).unwrap();
            if step + 1 < STEPS {
                seen.extend(env.observe().unwrap());
            }
        }
        let bits = |values: &[f32]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        assert!(bits(&seen) == bits(&sensed.lock().unwrap()), "{name} se mueve distinto");
        let expected = if limit == LIMIT { STEPS / LIMIT } else { 0 };
        assert_eq!(env.episodes(), [expected; WORLDS], "{name}");
    }
    assert!(repeated > 0, "ningún experimento repite la tarea");
}
