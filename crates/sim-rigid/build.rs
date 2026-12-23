use std::{
    env, fs,
    path::{Path, PathBuf},
};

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
    // Windows antepone \\?\ a las rutas completas, y los compiladores de C no lo entienden.
    let root = match root.to_str().and_then(|root| root.strip_prefix(r"\\?\")) {
        Some(plain) => PathBuf::from(plain),
        None => root,
    };
    cc::Build::new()
        .file("csrc/bridge.c")
        .file("csrc/scene.c")
        .include(root.join("include"))
        .warnings(true)
        .compile("sim_rigid_bridge");
    println!("cargo:rustc-link-search=native={}", root.join("lib").display());
    println!("cargo:rustc-link-lib=dylib=mujoco");
    if env::var("CARGO_CFG_WINDOWS").is_ok() {
        place_library(&root.join("lib/mujoco.dll"));
    }
}

/// Windows busca las bibliotecas junto al ejecutable: no hay un equivalente a `rpath`, que
/// en Linux se indica en `.cargo/config.toml`.
fn place_library(library: &Path) {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    // Lo que se ejecuta con Cargo, como las pruebas, la encuentra en `out`. Para abrir el
    // programa sin Cargo tiene que estar en target/<perfil>, y para un ejemplo, en su carpeta.
    let profile = out.ancestors().find(|folder| folder.ends_with("build")).and_then(Path::parent);
    let examples = profile.map(|profile| profile.join("examples"));
    for folder in [Some(out.as_path()), profile, examples.as_deref()].into_iter().flatten() {
        fs::create_dir_all(folder).unwrap();
        let target = folder.join("mujoco.dll");
        // Si un simulador la está usando, no se puede reemplazar, y ya es la misma.
        if fs::copy(library, &target).is_err() && !target.exists() {
            panic!("no se pudo copiar MuJoCo a {}", target.display());
        }
    }
    println!("cargo:rustc-link-search=native={}", out.display());
}
