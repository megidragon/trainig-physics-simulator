use std::sync::Arc;

use anyhow::Result;

use crate::{BodyBatch, Channel, NamedMeasure, WrenchBatch};

/// Motor de cuerpos rígidos: la capa base, siempre activa.
///
/// Es la frontera entre CPU y GPU. Hoy la implementa MuJoCo en CPU; un backend de
/// NVIDIA la implementará sin que cambien las capas, los experimentos ni el panel.
pub trait RigidBackend: Send {
    /// Descripción de la escena. No cambia durante la vida del backend.
    fn info(&self) -> &RigidInfo;

    /// Lleva todos los mundos a la pose inicial, con una variación distinta en cada uno.
    fn reset(&mut self, seed: u64, variation: &Variation) -> Result<()>;

    /// Lo mismo para algunos mundos, sin tocar los demás. Cada uno viene con el número del
    /// intento que empieza, que cambia su variación. Llegan ordenados por mundo.
    fn restart(&mut self, starts: &[(usize, u64)], seed: u64, variation: &Variation) -> Result<()>;

    /// Avanza todos los mundos `ticks` pasos con los controles y fuerzas vigentes.
    fn step(&mut self, ticks: u32) -> Result<()>;

    /// Pide que [`bodies`](Self::bodies) se mantenga al día. Cuesta cálculo en cada
    /// paso, así que solo se activa si alguna capa lo necesita.
    fn track_bodies(&mut self) -> Result<()>;

    /// Cuerpos en el instante actual. Exige haber llamado a [`track_bodies`](Self::track_bodies).
    fn bodies(&self) -> &BodyBatch;

    /// Lee `channels` en todos los mundos: una fila por mundo, con los canales seguidos.
    /// No admite medidas.
    /// Se calcula sobre una copia, así que leer no altera la simulación.
    fn read(&mut self, channels: &[Channel], out: &mut [f32]) -> Result<()>;

    /// Fija los controles: `mundos × actuadores`.
    fn set_controls(&mut self, controls: &[f32]);

    /// Fija las fuerzas externas. Siguen vigentes hasta la próxima llamada.
    fn set_wrenches(&mut self, wrench: &WrenchBatch);

    /// Estado completo de todos los mundos.
    fn save(&self) -> Vec<f64>;

    /// Recupera lo que devolvió [`save`](Self::save), con el mismo modelo y mundos.
    fn restore(&mut self, state: &[f64]) -> Result<()>;

    /// Modelo compilado, para que un estado guardado no dependa del archivo original.
    fn model_blob(&self) -> Vec<u8>;

    /// Extrae un mundo para dibujarlo y medirlo. No altera la simulación.
    fn view(&mut self, world: usize, out: &mut WorldView);

    /// Cantidad de mundos que en algún momento dieron valores inválidos.
    fn unstable_worlds(&self) -> usize;
}

/// Descripción fija de la escena, igual para todos los mundos.
#[derive(Clone, Debug, Default)]
pub struct RigidInfo {
    pub worlds: usize,
    /// Duración de un paso, en segundos.
    pub dt: f64,
    /// Cuerpos de un mundo. El primero es el entorno fijo.
    pub bodies: Vec<Body>,
    /// Formas que componen los cuerpos: sirven para chocar, dibujar y calcular fuerzas.
    pub geoms: Vec<Geom>,
    /// Superficies que usan las formas [`Shape::Mesh`] y [`Shape::Terrain`]. Solo sirven
    /// para dibujar, y pueden ser grandes: las copias de esta descripción las comparten.
    pub meshes: Arc<[Mesh]>,
    /// Cables, tendones y músculos con recorrido en el espacio.
    pub tendons: Vec<Tendon>,
    pub joints: Vec<Joint>,
    /// Sensores que define el modelo.
    pub sensors: Vec<Sensor>,
    /// Motores o músculos, en el orden de los controles.
    pub actuators: Vec<Actuator>,
    /// Lo que calculan los medidores del experimento. El motor no las conoce.
    pub measures: Vec<NamedMeasure>,
}

/// Cuerpo rígido.
#[derive(Clone, Debug, Default)]
pub struct Body {
    pub name: String,
    /// En kilogramos.
    pub mass: f64,
    /// Si es falso, está fijo al mundo.
    pub movable: bool,
}

/// Forma geométrica.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Plane,
    Sphere,
    Capsule,
    Ellipsoid,
    Cylinder,
    Box,
    /// Superficie cualquiera, por su lugar en [`RigidInfo::meshes`].
    Mesh(usize),
    /// Relieve del suelo, también en [`RigidInfo::meshes`].
    Terrain(usize),
    /// Existe en la simulación, pero no se sabe dibujar.
    Other,
}

/// Superficie de triángulos, en el marco de su forma.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<[f32; 3]>,
    /// Una por vértice.
    pub normals: Vec<[f32; 3]>,
    /// Vértices de cada triángulo, en sentido antihorario visto desde fuera.
    pub triangles: Vec<[u32; 3]>,
}

/// Cable, tendón o músculo. Por dónde pasa en cada instante está en [`WorldView::tendons`].
#[derive(Clone, Debug)]
pub struct Tendon {
    /// En metros. Solo sirve para dibujarlo.
    pub radius: f32,
    /// Rojo, verde, azul y opacidad, de 0 a 1.
    pub color: [f32; 4],
    /// Como en [`Geom::visible`].
    pub visible: bool,
}

/// Una forma unida a un cuerpo.
#[derive(Clone, Debug)]
pub struct Geom {
    pub shape: Shape,
    /// Índice en [`RigidInfo::bodies`].
    pub body: usize,
    /// Semiejes en metros, o radio y semilargo en cápsulas y cilindros. En una malla, los de
    /// la caja que la contiene; en un relieve, sus semilados y su altura.
    pub size: [f32; 3],
    /// Rojo, verde, azul y opacidad, de 0 a 1.
    pub color: [f32; 4],
    /// Centro respecto del centro de masa de su cuerpo, en el marco del cuerpo.
    pub offset: [f32; 3],
    /// Orientación `(w, x, y, z)` respecto del cuerpo.
    pub rotation: [f32; 4],
    /// Las invisibles son auxiliares: el visor y el viento las ignoran.
    pub visible: bool,
}

/// Articulación.
#[derive(Clone, Debug)]
pub struct Joint {
    pub name: String,
    /// El cuerpo que mueve, por su lugar en [`RigidInfo::bodies`].
    pub body: usize,
    pub kind: JointKind,
    /// En radianes o metros, si está limitada.
    pub range: Option<[f64; 2]>,
}

/// Qué movimiento permite una articulación.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JointKind {
    /// Suelto en el espacio: posición y cuaternión.
    Free,
    /// Rótula: cuaternión.
    Ball,
    /// Se desliza, en metros.
    Slide,
    /// Gira, en radianes.
    Hinge,
}

impl JointKind {
    /// Cantidad de valores de su posición y de su velocidad.
    pub(crate) fn sizes(self) -> [usize; 2] {
        match self {
            JointKind::Free => [7, 6],
            JointKind::Ball => [4, 3],
            JointKind::Slide | JointKind::Hinge => [1, 1],
        }
    }

    pub(crate) fn units(self) -> [&'static str; 2] {
        match self {
            JointKind::Free => ["m y cuaternión", "m/s y rad/s"],
            JointKind::Ball => ["cuaternión", "rad/s"],
            JointKind::Slide => ["m", "m/s"],
            JointKind::Hinge => ["rad", "rad/s"],
        }
    }
}

/// Sensor definido en el modelo.
#[derive(Clone, Debug)]
pub struct Sensor {
    pub name: String,
    /// Cantidad de valores que entrega.
    pub len: usize,
}

/// Motor o músculo que mueve una articulación.
#[derive(Clone, Debug)]
pub struct Actuator {
    pub name: String,
    /// Rango de control, si está limitado.
    pub range: Option<[f64; 2]>,
}

/// Diferencias iniciales entre mundos: amplitud máxima en cada articulación, en radianes
/// o metros (y por segundo en la velocidad).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Variation {
    pub position: f64,
    pub velocity: f64,
    /// Cuánto se corren los cuerpos sueltos, a los que no alcanza lo anterior: su lugar en
    /// [`RigidInfo::joints`], y los metros en cada eje.
    pub objects: Vec<(usize, [f64; 3])>,
}

/// Un mundo visto en un instante.
#[derive(Clone, Debug, Default)]
pub struct WorldView {
    /// Índice del mundo.
    pub world: usize,
    /// Posición de cada geometría.
    pub positions: Vec<[f32; 3]>,
    /// Rotación de cada geometría, por filas.
    pub rotations: Vec<[f32; 9]>,
    /// Tramos rectos de los tendones visibles.
    pub tendons: Vec<Segment>,
    /// Centro de masa de la primera criatura u objeto, en metros.
    pub com: [f64; 3],
    /// Velocidad de ese centro de masa, en m/s.
    pub velocity: [f64; 3],
    /// Del mundo entero, en julios.
    pub potential_energy: f64,
    /// Del mundo entero, en julios.
    pub kinetic_energy: f64,
    /// Puntos de contacto activos.
    pub contacts: usize,
}

/// Tramo recto de un tendón, en un instante.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    /// Su lugar en [`RigidInfo::tendons`].
    pub tendon: usize,
    pub ends: [[f32; 3]; 2],
}
