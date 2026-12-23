//! CubeCL encuentra sus tipos en secciones del ejecutable que el enlazador de MinGW descarta.
//! Esto las conserva en las pruebas y los ejemplos de este módulo. Otro ejecutable que lo use
//! necesita la misma opción.

use std::env;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let is = |key, value| env::var(key).is_ok_and(|found| found == value);
    if is("CARGO_CFG_TARGET_OS", "windows") && is("CARGO_CFG_TARGET_ENV", "gnu") {
        println!("cargo::rustc-link-arg=-Wl,--no-gc-sections");
    }
}
