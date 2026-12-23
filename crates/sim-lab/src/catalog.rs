use anyhow::{Context, Result, ensure};
use sim_core::{Controller, Kind, Layer};

/// Las capas y los controles que un experimento puede usar.
///
/// Es el único lugar donde se conecta una capa: el lector de experimentos y el panel la
/// conocen por su descripción.
pub struct Catalog {
    layers: Vec<Kind<dyn Layer>>,
    controls: Vec<Kind<dyn Controller>>,
}

impl Catalog {
    /// Lo que trae el simulador.
    pub fn builtin() -> Self {
        let mut controls = sim_core::builtin_controls();
        controls.extend([sim_brain::brain(), sim_brain::replay()]);
        Self { layers: vec![sim_air::wind()], controls }
    }

    /// Agrega una capa. Su identificador no puede estar en uso.
    pub fn add_layer(&mut self, kind: Kind<dyn Layer>) -> Result<()> {
        add(&mut self.layers, kind)
    }

    /// Agrega un control. Su identificador no puede estar en uso.
    pub fn add_control(&mut self, kind: Kind<dyn Controller>) -> Result<()> {
        add(&mut self.controls, kind)
    }

    /// Todas las capas, en el orden en que se agregaron.
    pub fn layers(&self) -> &[Kind<dyn Layer>] {
        &self.layers
    }

    /// Todos los controles, en el orden en que se agregaron.
    pub fn controls(&self) -> &[Kind<dyn Controller>] {
        &self.controls
    }

    pub fn layer(&self, id: &str) -> Result<&Kind<dyn Layer>> {
        find(&self.layers, id).with_context(|| format!("la capa {id} no existe"))
    }

    pub fn control(&self, id: &str) -> Result<&Kind<dyn Controller>> {
        find(&self.controls, id).with_context(|| format!("el control {id} no existe"))
    }
}

fn add<T: ?Sized>(kinds: &mut Vec<Kind<T>>, kind: Kind<T>) -> Result<()> {
    let id = &kind.spec().id;
    ensure!(find(kinds, id).is_err(), "ya existe otra pieza con el identificador {id}");
    kinds.push(kind);
    Ok(())
}

fn find<'a, T: ?Sized>(kinds: &'a [Kind<T>], id: &str) -> Result<&'a Kind<T>> {
    kinds.iter().find(|kind| kind.spec().id == id).with_context(|| {
        let ids: Vec<_> = kinds.iter().map(|kind| kind.spec().id.as_str()).collect();
        format!("disponibles: {}", ids.join(", "))
    })
}
