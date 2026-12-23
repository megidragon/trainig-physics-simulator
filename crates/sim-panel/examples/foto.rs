//! Fotografía una escena sin abrir ninguna ventana, con el mismo dibujo que el panel.
//!
//! Sirve para mirar un cuerpo mientras se lo construye, para revisar una sesión grabada y para
//! las imágenes de la documentación.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use eframe::egui::{self, Rect, Vec2, pos2};
use egui_kittest::Harness;
use glam::Vec3;
use image::{GenericImage, RgbaImage};
use sim_core::{Simulation, WorldView};
use sim_lab::{Catalog, Experiment, Library, open_recording};

#[path = "../src/camera.rs"]
#[allow(dead_code)]
mod camera;
#[path = "../src/render.rs"]
mod render;
#[path = "../src/theme.rs"]
#[allow(dead_code)]
mod theme;

const HELP: &str = "\
Uso: foto <experimento.toml | estado.simestado | autor/modulo:experimento> <foto.png> [opciones]

  --en 0,1.5,3     en qué segundos. Varias fotos van lado a lado, por filas de --columnas
  --columnas N     cuántas por fila (por defecto, 4)
  --tamano 480x480 de cada foto, en píxeles
  --vista -60,18   desde dónde se mira: giro y altura, en grados
  --centro x,y,z   a qué punto se mira. Sin él, encuadra toda la escena
  --distancia D    a cuántos metros. Sin ella, la que hace falta para que entre todo

Un experimento con un cerebro se fotografía sin él, con los motores en cero. Para verlo moverse se
graba una sesión (--guardar) y se fotografía el estado: repite lo que ordenó.";

struct Options {
    source: PathBuf,
    target: PathBuf,
    times: Vec<f64>,
    columns: usize,
    size: [u32; 2],
    view: [f32; 2],
    center: Option<[f32; 3]>,
    distance: Option<f32>,
}

impl Options {
    fn parse() -> Result<Self> {
        let mut args = std::env::args().skip(1);
        let (mut files, mut times, mut columns, mut size) = (vec![], vec![0.0], 4, [480, 480]);
        let (mut view, mut center, mut distance) = ([-60.0, 18.0], None, None);
        while let Some(arg) = args.next() {
            let mut numbers = |separator: char| -> Result<Vec<f64>> {
                let text = args.next().with_context(|| format!("falta el valor de {arg}"))?;
                let numbers = text.split(separator).map(|n| n.trim().parse());
                numbers.collect::<Result<_, _>>().with_context(|| format!("{arg} {text}"))
            };
            match arg.as_str() {
                "--en" => times = numbers(',')?,
                "--columnas" => columns = numbers(',')?[0] as usize,
                "--tamano" => size = exact(numbers('x')?)?.map(|n| n as u32),
                "--vista" => view = exact(numbers(',')?)?.map(|n| n as f32),
                "--centro" => center = Some(exact(numbers(',')?)?.map(|n| n as f32)),
                "--distancia" => distance = Some(numbers(',')?[0] as f32),
                _ if arg.starts_with("--") => bail!("opción desconocida: {arg}\n\n{HELP}"),
                _ => files.push(PathBuf::from(arg)),
            }
        }
        let [source, target] = files.try_into().ok().context(HELP)?;
        ensure!(
            columns > 0 && times.is_sorted(),
            "los segundos van en orden, y hace falta una columna"
        );
        Ok(Self { source, target, times, columns, size, view, center, distance })
    }
}

fn exact<const N: usize>(numbers: Vec<f64>) -> Result<[f64; N]> {
    let count = numbers.len();
    numbers.try_into().ok().with_context(|| format!("hacen falta {N} números, y hay {count}"))
}

fn open(source: &Path) -> Result<Simulation> {
    let mut catalog = Catalog::builtin();
    let (library, _) = Library::open("modulos");
    catalog.set_library(library);
    if source.extension().is_some_and(|e| e == "simestado") {
        return Ok(open_recording(source, &catalog)?.1);
    }
    let source = match source.to_str().and_then(|text| catalog.library().experiment(text)) {
        Some(found) if !source.exists() => found?,
        _ => source.to_path_buf(),
    };
    let mut experiment = Experiment::load(&source, &catalog)?;
    if experiment.has_brain() {
        experiment.control = Default::default();
    }
    experiment.mundos = 1;
    experiment.build(&catalog)
}

struct Photo {
    renderer: render::Renderer,
    camera: camera::Camera,
    simulation: Simulation,
    view: WorldView,
}

impl eframe::App for Photo {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let rect = ui.ctx().content_rect();
        let size = [rect.width() as u32, rect.height() as u32];
        let views = std::slice::from_ref(&self.view);
        let info = self.simulation.info();
        let image =
            self.renderer.draw(size, &self.camera, theme::HORIZON, info, views, &[Vec3::ZERO]);
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter().image(image, rect, uv, egui::Color32::WHITE);
    }
}

fn main() -> Result<()> {
    let options = Options::parse()?;
    let mut simulation = open(&options.source)?;
    let mut view = WorldView::default();
    simulation.view(0, &mut view);
    let (center, radius) = camera::bounds(simulation.info(), &view);
    let mut camera = camera::Camera::default();
    camera.frame(options.center.map_or(center, Vec3::from), radius);
    camera.look_from(options.view[0].to_radians(), options.view[1].to_radians());
    if let Some(distance) = options.distance {
        camera.distance = distance;
    }
    let [width, height] = options.size;
    let mut window = Harness::builder()
        .with_size(Vec2::new(width as f32, height as f32))
        .wgpu()
        .build_eframe(|cc| {
            let state = cc.wgpu_render_state.clone().expect("no hay aceleración gráfica");
            Photo { renderer: render::Renderer::new(state), camera, simulation, view }
        });

    let columns = options.columns.min(options.times.len()) as u32;
    let rows = (options.times.len() as u32).div_ceil(columns);
    let mut sheet = RgbaImage::new(columns * width, rows * height);
    for (i, time) in options.times.iter().enumerate() {
        let photo = window.state_mut();
        let ticks = (time / photo.simulation.info().dt).round() as u64;
        let left = ticks.saturating_sub(photo.simulation.tick());
        photo.simulation.run(left as u32, std::time::Duration::MAX)?;
        photo.simulation.view(0, &mut photo.view);
        window.run_steps(2);
        let image = window.render().map_err(anyhow::Error::msg)?;
        let (column, row) = (i as u32 % columns, i as u32 / columns);
        sheet.copy_from(&image, column * width, row * height)?;
    }
    sheet.save(&options.target)?;
    println!("{}", options.target.display());
    Ok(())
}
