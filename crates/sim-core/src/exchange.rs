/// Estado cinemático de todos los cuerpos de todos los mundos, en el marco global.
///
/// El cuerpo `b` del mundo `w` está en la posición `w * bodies + b`. El cuerpo 0 de cada
/// mundo es el entorno fijo.
#[derive(Clone, Debug, Default)]
pub struct BodyBatch {
    /// Cuerpos por mundo.
    pub bodies: usize,
    /// Centro de masa, en metros.
    pub com: Vec<[f32; 3]>,
    /// Orientación `(w, x, y, z)`.
    pub rotation: Vec<[f32; 4]>,
    /// Velocidad lineal del centro de masa, en m/s.
    pub linear: Vec<[f32; 3]>,
    /// Velocidad angular, en rad/s.
    pub angular: Vec<[f32; 3]>,
    /// Uno por mundo: por cuánto se multiplican ahí la masa de cada cuerpo de
    /// [`RigidInfo`](crate::RigidInfo) y su inercia. Es 1 salvo al variarlas entre mundos.
    pub mass: Vec<f32>,
}

impl BodyBatch {
    pub fn new(worlds: usize, bodies: usize) -> Self {
        let n = worlds * bodies;
        Self {
            bodies,
            com: vec![[0.0; 3]; n],
            rotation: vec![[1.0, 0.0, 0.0, 0.0]; n],
            linear: vec![[0.0; 3]; n],
            angular: vec![[0.0; 3]; n],
            mass: vec![1.0; worlds],
        }
    }
}

/// Fuerza y torque que las capas aplican en el centro de masa de cada cuerpo.
///
/// Cada elemento es `[fx, fy, fz, tx, ty, tz]` en N y N·m, en el marco global y con la misma indexación que [`BodyBatch`].
/// Las capas **suman** su aporte: nunca pisan el de otra.
#[derive(Clone, Debug, Default)]
pub struct WrenchBatch {
    /// Cuerpos por mundo.
    pub bodies: usize,
    pub values: Vec<[f32; 6]>,
}

impl WrenchBatch {
    pub fn new(worlds: usize, bodies: usize) -> Self {
        Self { bodies, values: vec![[0.0; 6]; worlds * bodies] }
    }

    pub fn clear(&mut self) {
        self.values.fill([0.0; 6]);
    }
}
