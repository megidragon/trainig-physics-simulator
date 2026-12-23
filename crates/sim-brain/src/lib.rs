//! Conexión con un cerebro que vive en otro programa.
//!
//! El cerebro es un servidor TCP que habla en líneas JSON. El simulador le cuenta lo que
//! siente el cuerpo y recibe lo que mueve, por turnos. Un archivo de nervios une los nombres
//! de uno y otro. El protocolo completo está en `docs/cerebros.md`.

mod brain;
mod eye;
mod link;
mod nerves;
mod recording;

pub use brain::{BRAIN, brain};
pub use link::is_local;
pub use recording::{RECORDING, is_recorded, replay};
