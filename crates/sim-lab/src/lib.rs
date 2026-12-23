//! Laboratorio: definición de experimentos, sesiones en marcha y estados guardados.
//!
//! Es lo que comparten el panel y la línea de comandos.

mod catalog;
mod experiment;
mod library;
mod live;
pub mod machine;
mod modules;
mod session;
mod states;

pub use catalog::Catalog;
pub use experiment::{
    AddedConfig, AttemptsConfig, ControlConfig, Experiment, LayerConfig, Surroundings,
    VariationConfig, check_module, list_experiments, list_module_experiments,
};
pub use library::{Candidate, Library};
pub use live::{Broadcast, Live, list_live};
pub use modules::{Module, Piece, PieceKind, Version};
pub use session::{Command, Notice, Pace, Progress, Reading, Sample, Session, Status};
pub use states::{Saved, SavedState, StateStore, open_recording, open_state};
