use anyhow::{Result, ensure};

use crate::{BodyBatch, RigidInfo, WrenchBatch};

/// Lo que una capa puede ver en cada paso.
pub struct LayerContext<'a> {
    /// Pasos dados desde el inicio.
    pub tick: u64,
    /// Duración del paso, en segundos.
    pub dt: f64,
    /// Para derivar números al azar con [`rng`](crate::rng).
    pub seed: u64,
    /// Descripción de la escena, igual para todos los mundos.
    pub info: &'a RigidInfo,
    /// Posición y velocidad de los cuerpos al empezar el paso.
    pub bodies: &'a BodyBatch,
}

/// Una capa de simulación sobre la base: aire, agua, suelo, química.
///
/// Una capa que no se agrega a la simulación no existe: no reserva memoria ni se
/// llama. Trabaja siempre sobre el lote completo de mundos.
///
/// Para que la simulación siga siendo reproducible, el resultado de [`step`](Self::step)
/// solo puede depender del contexto y del estado propio: nada de relojes, generadores
/// globales ni del orden en que terminan los hilos.
///
/// # Ejemplo
///
/// Una capa que sostiene parte del peso de cada cuerpo, sin estado propio:
///
/// ```
/// use sim_core::{Layer, LayerContext, WrenchBatch};
///
/// struct Lift {
///     /// Fracción del peso que se compensa.
///     fraction: f32,
/// }
///
/// impl Layer for Lift {
///     fn name(&self) -> &'static str {
///         "sustentacion"
///     }
///
///     fn step(&mut self, ctx: &LayerContext, wrench: &mut WrenchBatch) {
///         for world in wrench.values.chunks_mut(wrench.bodies) {
///             for (body, force) in ctx.info.bodies.iter().zip(world) {
///                 if body.movable {
///                     force[2] += self.fraction * body.mass as f32 * 9.81;
///                 }
///             }
///         }
///     }
/// }
/// # use sim_core::{Body, BodyBatch, RigidInfo};
/// # let bodies = vec![Body { mass: 0.0, movable: false }, Body { mass: 2.0, movable: true }];
/// # let info = RigidInfo { worlds: 3, dt: 0.01, bodies, ..Default::default() };
/// # let state = BodyBatch::new(3, 2);
/// # let ctx = LayerContext { tick: 0, dt: 0.01, seed: 0, info: &info, bodies: &state };
/// # let mut wrench = WrenchBatch::new(3, 2);
/// # Lift { fraction: 0.5 }.step(&ctx, &mut wrench);
/// # assert_eq!(wrench.values[4], [0.0; 6]);
/// # assert!((wrench.values[5][2] - 9.81).abs() < 1e-5);
/// ```
pub trait Layer: Send {
    /// Identificador estable. Nombra su sección en los estados guardados.
    fn name(&self) -> &'static str;

    /// Avanza un paso y suma sus fuerzas a `wrench`.
    fn step(&mut self, ctx: &LayerContext, wrench: &mut WrenchBatch);

    /// Vuelve al estado inicial.
    fn reset(&mut self) {}

    /// Estado interno, vacío si la capa no recuerda nada entre pasos.
    fn save(&self) -> Vec<u8> {
        Vec::new()
    }

    /// Recupera lo que devolvió [`save`](Self::save).
    fn restore(&mut self, state: &[u8]) -> Result<()> {
        ensure!(
            state.is_empty(),
            "la capa {} no guarda estado, pero el archivo trae uno",
            self.name()
        );
        Ok(())
    }
}
