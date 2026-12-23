use anyhow::{Result, anyhow, ensure};
use sim_lab::{Catalog, machine};
use sim_panel::{Folders, Panel};

fn main() -> Result<()> {
    // Antes que nada: los hilos que se creen después heredan el límite de CPU.
    let budget = machine::apply_local_settings(".".as_ref())?;
    let folders = Folders {
        experiments: "experimentos".into(),
        states: "estados".into(),
        modules: "modulos".into(),
    };
    ensure!(
        folders.experiments.is_dir(),
        "no se encontró la carpeta «experimentos»: ejecute el simulador desde la raíz del proyecto"
    );
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Simulador")
            .with_app_id("simulador")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1000.0, 640.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "simulador",
        options,
        Box::new(move |cc| Ok(Box::new(Panel::new(cc, folders, Catalog::builtin(), budget)?))),
    )
    .map_err(|e| anyhow!("no se pudo abrir la ventana: {e}"))
}
