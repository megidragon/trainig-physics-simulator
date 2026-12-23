//! Laboratorio: definición de experimentos, sesiones en marcha y estados guardados.
//!
//! Es lo que comparten el panel y la línea de comandos.

mod catalog;
mod experiment;
pub mod machine;
mod session;
mod states;

pub use catalog::Catalog;
pub use experiment::{ControlConfig, Experiment, LayerConfig, VariationConfig, list_experiments};
pub use session::{Command, Notice, Pace, Reading, Sample, Session, Status};
pub use states::{Saved, SavedState, StateStore, open_recording, open_state};
