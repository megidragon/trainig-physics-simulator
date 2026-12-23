use anyhow::{Context, Result, anyhow, bail, ensure};
use sim_lab::{Catalog, machine};
use sim_panel::{Folders, Panel};

fn main() -> Result<()> {
    // Antes que nada: los hilos que se creen después heredan el límite de CPU.
    let budget = machine::apply_local_settings(".".as_ref())?;
    let folders = Folders {
        experiments: "experimentos".into(),
        states: "estados".into(),
        modules: "modulos".into(),
        live: "en-vivo".into(),
    };
    let mut args = std::env::args().skip(1);
    let live = match args.next().as_deref() {
        None => None,
        Some("--en-vivo") => Some(args.next().context("falta el nombre de --en-vivo")?),
        Some(other) => bail!(
            "opción desconocida: {other}\n\n  --en-vivo NOMBRE  abre lo que otro programa muestra con ese nombre"
        ),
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
        Box::new(move |cc| {
            let mut panel = Panel::new(cc, folders, Catalog::builtin(), budget)?;
            if let Some(name) = live {
                panel.await_live(name);
            }
            Ok(Box::new(panel))
        }),
    )
    .map_err(|e| anyhow!("no se pudo abrir la ventana: {e}"))
}
