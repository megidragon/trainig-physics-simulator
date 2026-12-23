use std::{env, path::PathBuf};

fn main() {
    let default =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../vendor/mujoco");
    let root = env::var_os("MUJOCO_DIR").map_or(default, PathBuf::from);
    println!("cargo:rerun-if-env-changed=MUJOCO_DIR");
    println!("cargo:rerun-if-changed=csrc");
    println!("cargo:rerun-if-changed={}", root.join("VERSION").display());

    let Ok(root) = root.canonicalize() else {
        panic!("no se encontró MuJoCo en {}: ejecute scripts/instalar-mujoco.sh", root.display());
    };
    cc::Build::new()
        .file("csrc/bridge.c")
        .file("csrc/scene.c")
        .include(root.join("include"))
        .warnings(true)
        .compile("sim_rigid_bridge");
    println!("cargo:rustc-link-search=native={}", root.join("lib").display());
    println!("cargo:rustc-link-lib=dylib=mujoco");
}
