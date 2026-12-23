//! Núcleo del simulador: mundos en lote, capas, control y estados guardados.
//!
//! No conoce ningún motor físico concreto ni el visor. La capa base se conecta
//! mediante [`RigidBackend`], las demás mediante [`Layer`] y quien mueve los motores
//! mediante [`Controller`]. Un [`Kind`] describe una pieza y sabe construirla. Los datos que cruzan
//! esas fronteras son arreglos contiguos de todos los mundos, sin punteros ni
//! objetos por cuerpo, para que un backend de GPU pueda implementarlas después.

mod attempts;
mod channel;
mod control;
mod exchange;
mod layer;
mod meter;
mod rigid;
pub mod rng;
mod simulation;
mod snapshot;
mod spec;

pub use attempts::{Attempts, Current, Repeat, Tally};
pub use channel::{Channel, ChannelInfo, Quantity, similar};
pub use control::{ControlContext, Controller, Readiness, builtin_controls};
pub use exchange::{BodyBatch, WrenchBatch};
pub use layer::{Layer, LayerContext};
pub use meter::{Measure, Meter, Meters, NamedMeasure, builtin_meters};
pub use rigid::{
    Actuator, Body, Geom, Joint, JointKind, Mesh, RigidBackend, RigidInfo, Segment, Sensor, Shape,
    Tendon, Variation, WorldView,
};
pub use simulation::Simulation;
pub use snapshot::{Snapshot, SnapshotHeader};
pub use spec::{Kind, Param, ParamKind, Params, Spec, Value};
