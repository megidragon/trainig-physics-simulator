//! Núcleo del simulador: mundos en lote, capas, control y estados guardados.
//!
//! No conoce ningún motor físico concreto ni el visor. La capa base se conecta
//! mediante [`RigidBackend`] y las demás mediante [`Layer`]. Los datos que cruzan
//! esas fronteras son arreglos contiguos de todos los mundos, sin punteros ni
//! objetos por cuerpo, para que un backend de GPU pueda implementarlas después.

mod control;
mod exchange;
mod layer;
mod rigid;
pub mod rng;
mod simulation;
mod snapshot;

pub use control::Control;
pub use exchange::{BodyBatch, WrenchBatch};
pub use layer::{Layer, LayerContext};
pub use rigid::{Actuator, Body, Geom, RigidBackend, RigidInfo, Shape, Variation, WorldView};
pub use simulation::Simulation;
pub use snapshot::{Snapshot, SnapshotHeader};
