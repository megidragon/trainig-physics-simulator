use std::f32::consts::FRAC_PI_2;

use glam::{
    Mat4, Vec3,
    camera::rh::{proj, view},
};
use sim_core::{RigidInfo, Shape, WorldView};

const FIELD_OF_VIEW: f32 = 0.7;

/// Cámara que gira alrededor de un punto.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub target: Vec3,
    pub distance: f32,
    yaw: f32,
    pitch: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self { target: Vec3::new(0.0, 0.0, 0.5), distance: 5.0, yaw: -1.05, pitch: 0.32 }
    }
}

impl Camera {
    /// Encuadra una zona sin cambiar el ángulo.
    pub fn frame(&mut self, center: Vec3, radius: f32) {
        self.target = center;
        self.distance = (radius / (FIELD_OF_VIEW * 0.5).sin()).clamp(0.5, 200.0);
    }

    /// Mira desde un giro y una altura, en radianes.
    #[allow(dead_code)] // La usa el ejemplo `foto`.
    pub fn look_from(&mut self, yaw: f32, pitch: f32) {
        (self.yaw, self.pitch) = (yaw, pitch);
    }

    fn outward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(cp * cy, cp * sy, sp)
    }

    pub fn eye(&self) -> Vec3 {
        self.target + self.outward() * self.distance
    }

    /// Los movimientos vienen en fracciones del alto de la imagen.
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 3.5;
        self.pitch = (self.pitch + dy * 3.5).clamp(-0.1, FRAC_PI_2 - 0.01);
    }

    pub fn pan(&mut self, dx: f32, dy: f32) {
        let out = self.outward();
        let right = Vec3::Z.cross(out).normalize();
        let scale = 2.0 * self.distance * (FIELD_OF_VIEW * 0.5).tan();
        self.target += (out.cross(right) * dy - right * dx) * scale;
    }

    pub fn zoom(&mut self, factor: f32) {
        self.distance = (self.distance / factor).clamp(0.2, 200.0);
    }

    pub fn matrix(&self, aspect: f32) -> Mat4 {
        // En ventanas angostas se conserva el campo horizontal, para no recortar la escena.
        let fov = if aspect < 1.0 {
            2.0 * ((FIELD_OF_VIEW * 0.5).tan() / aspect).atan()
        } else {
            FIELD_OF_VIEW
        };
        let (near, far) = (self.distance * 0.02, self.distance * 20.0 + 500.0);
        let projection = proj::directx::perspective(fov, aspect, near, far);
        projection * view::look_at_mat4(self.eye(), self.target, Vec3::Z)
    }
}

/// Centro y radio de lo que se ve en un mundo, hasta el suelo si lo hay.
pub fn bounds(info: &RigidInfo, view: &WorldView) -> (Vec3, f32) {
    let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for (geom, &position) in info.geoms.iter().zip(&view.positions) {
        let [a, b, c] = geom.size;
        let reach = match geom.shape {
            _ if !geom.visible => continue,
            Shape::Plane | Shape::Terrain(_) | Shape::Other => continue,
            Shape::Sphere => a,
            Shape::Capsule => a + b,
            Shape::Cylinder => a.hypot(b),
            Shape::Ellipsoid => a.max(b).max(c),
            Shape::Box | Shape::Mesh(_) => Vec3::new(a, b, c).length(),
        };
        low = low.min(Vec3::from(position) - reach);
        high = high.max(Vec3::from(position) + reach);
    }
    if low.x > high.x {
        return (Vec3::ZERO, 1.0);
    }
    // Lo que está en el aire va a caer: conviene que el suelo entre en el cuadro.
    if info.geoms.iter().any(|g| g.shape == Shape::Plane) {
        low.z = high.z.min(0.0);
    }
    ((low + high) * 0.5, ((high - low) * 0.5).length().max(0.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_is_centered_and_up_is_up() {
        let mut camera = Camera::default();
        camera.frame(Vec3::new(1.0, 2.0, 0.5), 1.0);
        let m = camera.matrix(1.6);
        let center = m.project_point3(camera.target);
        assert!(center.x.abs() < 1e-5 && center.y.abs() < 1e-5 && (0.0..1.0).contains(&center.z));
        let above = m.project_point3(camera.target + Vec3::Z);
        assert!(above.y > 0.1);
        assert!(m.project_point3(camera.target + Vec3::Z * 0.99).y < 1.0, "no entra en el cuadro");
    }

    #[test]
    fn dragging_moves_the_scene_with_the_pointer() {
        let mut camera = Camera::default();
        let point = camera.target;
        camera.pan(0.1, 0.2);
        let p = camera.matrix(1.0).project_point3(point);
        // Una fracción del alto son dos unidades de pantalla; el eje vertical va invertido.
        assert!((p.x - 0.2).abs() < 0.01 && (p.y + 0.4).abs() < 0.02, "{p}");
    }
}
