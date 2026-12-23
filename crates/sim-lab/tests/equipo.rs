//! En un archivo aparte porque cambia la afinidad de todo el proceso.
#![cfg(target_os = "linux")]

use sim_lab::machine::{LOCAL_FILE, apply_local_settings};

#[test]
fn local_file_limits_the_whole_process() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(LOCAL_FILE);

    let before = std::thread::available_parallelism().unwrap().get();
    assert_eq!(apply_local_settings(folder.path()).unwrap().allowed, before);

    std::fs::write(&path, "cpu_maximo = 0").unwrap();
    assert!(apply_local_settings(folder.path()).is_err());
    std::fs::write(&path, "cpu_maxima = 50").unwrap();
    assert!(apply_local_settings(folder.path()).is_err());

    std::fs::write(&path, "cpu_maximo = 25").unwrap();
    let budget = apply_local_settings(folder.path()).unwrap();
    assert_eq!(budget.allowed, (budget.total / 4).max(1).min(before));
    let inherited = std::thread::spawn(|| std::thread::available_parallelism().unwrap().get());
    assert_eq!(inherited.join().unwrap(), budget.allowed);
}
