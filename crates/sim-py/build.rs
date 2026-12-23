use std::{env, path::PathBuf};

/// Python carga el módulo desde su propia carpeta de paquetes, donde no sirven las rutas
/// relativas de `.cargo/config.toml`: hay que anotar en él dónde está MuJoCo.
fn main() {
    if env::var_os("CARGO_CFG_UNIX").is_none() {
        return;
    }
    let default =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../vendor/mujoco");
    let root = env::var_os("MUJOCO_DIR").map_or(default, PathBuf::from);
    println!("cargo:rerun-if-env-changed=MUJOCO_DIR");
    println!("cargo:rerun-if-changed=build.rs");
    // Si no existe, el error lo explica sim-rigid.
    if let Ok(lib) = root.join("lib").canonicalize() {
        println!("cargo:rustc-link-arg-cdylib=-Wl,-rpath,{}", lib.display());
    }
}
