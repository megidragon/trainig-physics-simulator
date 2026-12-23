use std::path::{Path, PathBuf};

use sim_lab::{Catalog, Experiment};

pub fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../experimentos")
}

pub fn experiment(file: &str) -> Experiment {
    Experiment::load(&folder().join(file), &Catalog::builtin()).unwrap()
}
