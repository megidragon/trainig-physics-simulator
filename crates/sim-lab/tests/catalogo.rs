//! Lectura de capas y controles a partir de su descripción, y capas agregadas desde fuera.

mod comun;

use anyhow::{Result, ensure};
use comun::{experiment, folder};
use sim_core::{
    ControlContext, Controller, Kind, Layer, LayerContext, Param, ParamKind, Spec, WorldView,
    WrenchBatch,
};
use sim_lab::{Catalog, Experiment, LayerConfig, StateStore, open_state};

/// Lee un experimento con ese agregado al final.
fn parse(extra: &str, catalog: &Catalog) -> Result<Experiment> {
    let file = tempfile::NamedTempFile::new()?;
    let model = folder().join("../modelos/pelotas.xml").canonicalize()?;
    std::fs::write(&file, format!("nombre = \"x\"\nmodelo = {model:?}\n{extra}"))?;
    Experiment::load(file.path(), catalog)
}

#[test]
fn errors_say_where_and_what() {
    for (text, expected) in [
        ("[capas.vieno]", "la capa vieno no existe: disponibles: viento"),
        ("[capas.brisa]\nusa = \"vieno\"", "la capa vieno no existe"),
        ("[capas.\"mi viento\"]\nusa = \"viento\"", "solo admite minúsculas"),
        ("[capas.viento]\nvelosidad = [1, 0, 0]", "en capas.viento: velosidad no existe. Admite:"),
        ("[capas.viento]\nvelocidad = 3", "velocidad: debe ser una lista de 3 números"),
        ("[capas.viento]\ndensidad = -1", "densidad: no puede ser menor que 0"),
        ("[capas.viento]\ndensidad = inf", "densidad: debe ser un número finito"),
        ("[medidas.tarea]", "el medidor tarea no existe: disponibles: llevar"),
        ("[medidas.tarea]\nusa = \"llevar\"", "en medidas.tarea: falta objeto"),
        ("[intentos]\nsegundos = 1", "missing field `logro`"),
        ("[intentos]\nlogro = \"x\"\nsegundos = 0", "segundos debe ser mayor que cero"),
        ("[variacion.objetos]\nx = [0, inf, 0]", "variacion.objetos debe tener valores finitos"),
        ("[control]\ntipo = \"red\"", "el control red no existe: disponibles: ninguno, azar"),
        ("[control]\ntipo = \"azar\"\namplitud = 2", "en control: amplitud: no puede ser mayor"),
        ("[control]\ntipo = \"senoidal\"\nfrecuencia = 1", "en control: falta amplitud"),
    ] {
        let error = format!("{:#}", parse(text, &Catalog::builtin()).unwrap_err());
        assert!(error.contains(expected), "{text}: {error}");
    }
}

/// Lo que depende de la escena se comprueba al armarla.
#[test]
fn attempts_need_a_measure_and_loose_bodies() {
    for (text, expected) in [
        (
            "[intentos]\nlogro = \"medida/tarea/logrado\"\nsegundos = 1",
            "en intentos: no existe medida/tarea/logrado",
        ),
        (
            "[intentos]\nlogro = \"cuerpo/playa/contacto\"\nsegundos = 1",
            "en intentos: logro tiene que ser una medida, y cuerpo/playa/contacto no lo es",
        ),
        (
            "[variacion.objetos]\npelota = [1, 0, 0]",
            "en variacion.objetos: pelota no es un cuerpo suelto. Los hay: playa, futbol, piedra",
        ),
    ] {
        let built = parse(text, &Catalog::builtin()).unwrap().build(&Catalog::builtin());
        let error = format!("{:#}", built.err().unwrap());
        assert!(error.contains(expected), "{text}: {error}");
    }
}

/// Dos vientos opuestos con la mitad de fuerza se anulan, y cada uno guarda lo suyo.
#[test]
fn the_same_layer_can_be_used_twice() {
    let e = parse(
        "[capas.viento]\nvelocidad = [3, 0, 0]\n\
         [capas.vuelta]\nusa = \"viento\"\nvelocidad = [-3, 0, 0]",
        &Catalog::builtin(),
    )
    .unwrap();
    let mut s = e.build(&Catalog::builtin()).unwrap();
    s.advance(100).unwrap();
    let mut view = WorldView::default();
    s.view(0, &mut view);
    assert!(view.velocity[0].abs() < 1e-5 && view.velocity[2] < -0.5, "{:?}", view.velocity);
    let names: Vec<_> = s.save(String::new()).sections.into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["modelo", "base", "capa.viento", "capa.vuelta"]);
}

/// Los estados de la primera versión guardaban la configuración con este texto.
#[test]
fn reads_what_the_first_version_saved() {
    for (file, control, layers) in [
        (
            "04-viento.toml",
            r#"{"tipo":"ninguno"}"#,
            r#"{"viento":{"velocidad":[3.0,0.0,0.0],"densidad":1.204,"arrastre":0.47}}"#,
        ),
        (
            "06-humanoide.toml",
            r#"{"tipo":"azar","amplitud":0.8,"periodo":0.1}"#,
            r#"{"viento":null}"#,
        ),
        (
            "05-cuadrupedo.toml",
            r#"{"tipo":"senoidal","frecuencia":3.0,"amplitud":[0.0,0.2,0.3],"centro":[0.0,0.8,-1.45],"fase":[0.0,0.0,0.25,0.0,0.5,0.75,0.0,0.5,0.75,0.0,0.0,0.25]}"#,
            r#"{"viento":null}"#,
        ),
    ] {
        let current = experiment(file);
        let mut old = serde_json::to_value(&current).unwrap();
        old["control"] = serde_json::from_str(control).unwrap();
        old["capas"] = serde_json::from_str(layers).unwrap();
        let mut old: Experiment = serde_json::from_value(old).unwrap();
        old.complete(&Catalog::builtin()).unwrap();
        assert_eq!(old, current);
    }
}

/// Un valor cualquiera sobrevive a guardarse como texto.
#[test]
fn saved_numbers_do_not_change() {
    let mut e = experiment("04-viento.toml");
    for i in 1..2000 {
        let value = 10.0 * (i as f64 * 0.618_033_988_749_894_9).fract();
        e.paso = Some(value);
        e.capas.get_mut("viento").unwrap().valores.set("densidad", value);
        let text = serde_json::to_string(&e).unwrap();
        assert_eq!(serde_json::from_str::<Experiment>(&text).unwrap(), e);
    }
}

/// Empuja hacia arriba cada vez más: recuerda cuántos pasos dio.
struct Push {
    force: f32,
    steps: u32,
    fail_at: u32,
}

impl Layer for Push {
    fn step(&mut self, _: &LayerContext, wrench: &mut WrenchBatch) -> Result<()> {
        ensure!(self.steps != self.fail_at, "se agotó la batería");
        self.steps += 1;
        for world in wrench.values.chunks_mut(wrench.bodies) {
            world[1][2] += self.force * self.steps as f32;
        }
        Ok(())
    }

    fn reset(&mut self) {
        self.steps = 0;
    }

    fn save(&self) -> Vec<u8> {
        self.steps.to_le_bytes().into()
    }

    fn restore(&mut self, state: &[u8]) -> Result<()> {
        self.steps = u32::from_le_bytes(state.try_into()?);
        Ok(())
    }
}

/// Cada decisión depende de la anterior.
struct Counter(u32);

impl Controller for Counter {
    fn interval(&self) -> Option<u64> {
        Some(7)
    }

    fn decide(&mut self, _: &ControlContext, commands: &mut [f32]) -> Result<()> {
        assert!(commands.iter().all(|c| *c == 0.0));
        self.0 += 1;
        commands.fill((self.0 as f32 * 0.3).sin());
        Ok(())
    }

    fn reset(&mut self) {
        self.0 = 0;
    }

    fn save(&self) -> Vec<u8> {
        self.0.to_le_bytes().into()
    }

    fn restore(&mut self, state: &[u8]) -> Result<()> {
        self.0 = u32::from_le_bytes(state.try_into()?);
        Ok(())
    }
}

/// El catálogo incluido, más una capa y un control con memoria propia.
fn extended() -> Catalog {
    let spec =
        |id: &str, params| Spec { id: id.into(), name: id.into(), help: String::new(), params };
    let mut catalog = Catalog::builtin();
    let params = vec![
        Param::new("fuerza", "Fuerza", ParamKind::ANY).default(0.001),
        Param::new("falla", "Falla", ParamKind::POSITIVE).default(1e9),
    ];
    let push = Kind::new(spec("autor/prueba:empuje", params), |p, _| {
        let (force, fail_at) = (p.number("fuerza") as f32, p.number("falla") as u32);
        Ok(Box::new(Push { force, steps: 0, fail_at }) as Box<dyn Layer>)
    });
    catalog.add_layer(push.unwrap()).unwrap();
    let counter =
        Kind::new(spec("contador", vec![]), |_, _| Ok(Box::new(Counter(0)) as Box<dyn Controller>));
    catalog.add_control(counter.unwrap()).unwrap();
    assert!(catalog.add_layer(sim_air::wind()).is_err(), "aceptó un identificador repetido");
    catalog
}

fn with_memory() -> Experiment {
    let mut e = experiment("05-cuadrupedo.toml");
    e.mundos = 2;
    e.control = sim_lab::ControlConfig { tipo: "contador".into(), ..Default::default() };
    let layer = LayerConfig { usa: Some("autor/prueba:empuje".into()), ..Default::default() };
    e.capas.insert("empuje".into(), layer);
    e.complete(&extended()).unwrap();
    e
}

#[test]
fn added_pieces_with_memory_are_saved_and_restored() {
    let (catalog, e) = (extended(), with_memory());
    let folder = tempfile::tempdir().unwrap();
    let mut s = e.build(&catalog).unwrap();
    s.advance(51).unwrap();
    let path = StateStore::new(folder.path()).save("mitad", &e, &mut s).unwrap().path;
    s.advance(60).unwrap();
    let reference = s.save(String::new());
    assert!(reference.section("control").is_ok());

    let (loaded, mut resumed) = open_state(&path, &catalog).unwrap();
    assert_eq!(loaded, e);
    resumed.advance(60).unwrap();
    assert!(resumed.save(String::new()) == reference);
    s.reset().unwrap();
    s.advance(111).unwrap();
    assert!(s.save(String::new()) == reference);

    // Sin la capa instalada se explica cuál falta, y el estado se sigue pudiendo listar.
    let error = open_state(&path, &Catalog::builtin()).err().unwrap();
    assert!(
        format!("{error:#}").contains("autor/prueba:empuje no existe")
            || format!("{error:#}").contains("contador no existe"),
        "{error:#}"
    );
    assert_eq!(StateStore::new(folder.path()).list().0.len(), 1);
}

#[test]
fn a_failing_layer_stops_the_simulation_with_its_reason() {
    let mut e = with_memory();
    e.capas.get_mut("empuje").unwrap().valores.set("falla", 20.0);
    let mut s = e.build(&extended()).unwrap();
    let error = format!("{:#}", s.advance(50).unwrap_err());
    assert_eq!(error, "en la capa empuje: se agotó la batería");
    assert_eq!(s.tick(), 20);
}

/// Si una parte rechaza su estado, las que ya lo habían cargado vuelven atrás.
#[test]
fn a_rejected_state_changes_nothing() {
    let mut s = with_memory().build(&extended()).unwrap();
    s.advance(30).unwrap();
    let mut damaged = s.save(String::new());
    s.advance(30).unwrap();
    let before = s.save(String::new());
    for name in ["control", "base"] {
        let section = damaged.sections.iter_mut().find(|(n, _)| n == name).unwrap();
        let good = std::mem::replace(&mut section.1, vec![0; 16]);
        assert!(s.restore(&damaged).is_err());
        assert!(s.save(String::new()) == before, "{name} dejó la simulación a medias");
        damaged.sections.iter_mut().find(|(n, _)| n == name).unwrap().1 = good;
    }
    s.restore(&damaged).unwrap();
    assert_eq!(s.tick(), 30);
}
