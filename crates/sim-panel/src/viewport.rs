//! Vista 3D de los mundos elegidos.

use egui::{PointerButton, Rect, Sense, Ui, pos2};
use glam::Vec3;
use sim_core::{Geom, RigidInfo, Shape, WorldView};

use crate::{
    camera::{Camera, bounds},
    render::Renderer,
    theme,
};

/// Cómo se mira una sesión.
pub struct Viewpoint {
    camera: Camera,
    pub follow: bool,
    /// Distancia entre mundos vecinos, fijada con la primera imagen.
    spacing: Option<f32>,
    /// Desde dónde se sigue al primer mundo.
    followed: Option<Vec3>,
    /// Mundos que se veían en el último encuadre.
    framed: usize,
}

impl Default for Viewpoint {
    fn default() -> Self {
        Self { camera: Camera::default(), follow: true, spacing: None, followed: None, framed: 0 }
    }
}

impl Viewpoint {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        renderer: &mut Renderer,
        info: &RigidInfo,
        views: &[WorldView],
    ) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let Some(first) = views.first() else { return };
        let (center, radius) = bounds(info, first);
        let spacing = *self.spacing.get_or_insert(spacing(info, radius));
        let offsets = grid(views.len(), spacing);
        let com = Vec3::new(first.com[0] as f32, first.com[1] as f32, 0.0);

        if self.followed.is_none() || self.framed != views.len() || response.double_clicked() {
            let middle = offsets.iter().sum::<Vec3>() / offsets.len() as f32;
            let spread = offsets.iter().map(|o| o.distance(middle)).fold(0.0, f32::max);
            self.camera.frame(center + middle, radius + spread);
            self.followed = Some(com);
            self.framed = views.len();
        }
        // La cámara se corre lo mismo que se corrió el cuerpo, sin seguir sus saltos.
        if let Some(before) = &mut self.followed {
            if self.follow {
                self.camera.target += com - *before;
            }
            *before = com;
        }

        let drag = response.drag_delta() / rect.height();
        if response.dragged_by(PointerButton::Primary) && !ui.input(|i| i.modifiers.shift) {
            self.camera.orbit(drag.x, drag.y);
        } else if response.dragged() {
            self.camera.pan(drag.x, drag.y);
        }
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            self.camera.zoom((scroll * 0.004).exp() * pinch);
        }

        let pixels = ui.ctx().pixels_per_point();
        let size = [rect.width(), rect.height()].map(|s| (s * pixels).round() as u32);
        let image = renderer.draw(size, &self.camera, theme::HORIZON, info, views, &offsets);
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter().image(image, rect, uv, egui::Color32::WHITE);
    }

    /// Vuelve a encuadrar con la próxima imagen.
    pub fn reframe(&mut self) {
        self.followed = None;
    }
}

/// Un relieve ocupa su lugar: si los mundos se encimaran, no se sabría quién pisa cuál.
fn spacing(info: &RigidInfo, radius: f32) -> f32 {
    let terrain = |g: &&Geom| g.visible && matches!(g.shape, Shape::Terrain(_));
    let sides = info.geoms.iter().filter(terrain).map(|g| 2.0 * g.size[0].max(g.size[1]));
    sides.fold(radius * 1.8, f32::max)
}

/// Reparte los mundos en una cuadrícula, con el primero adelante.
fn grid(count: usize, spacing: f32) -> Vec<Vec3> {
    let columns = (count as f32).sqrt().ceil() as usize;
    (0..count)
        .map(|i| Vec3::new((i % columns) as f32, (i / columns) as f32, 0.0) * spacing)
        .collect()
}
