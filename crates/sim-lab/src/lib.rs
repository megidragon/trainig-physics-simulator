//! Laboratorio: definición de experimentos, sesiones en marcha y estados guardados.
//!
//! Es lo que comparten el panel y la línea de comandos.

mod experiment;
pub mod machine;
mod session;
mod states;

pub use experiment::{ControlConfig, Experiment, Layers, VariationConfig, Wind, list_experiments};
pub use session::{Command, Notice, Pace, Sample, Session, Status};
pub use states::{SavedState, StateStore, open_state};
