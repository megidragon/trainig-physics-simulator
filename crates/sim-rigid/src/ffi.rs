//! Declaraciones de `csrc/` y de la API por lotes de MuJoCo (`mjbatch.h`).

use std::ffi::{c_char, c_int, c_void};

macro_rules! opaque {
    ($($name:ident),*) => {$(
        #[repr(C)]
        pub struct $name { _private: [u8; 0] }
    )*};
}
opaque!(Model, Batch, Data, Spec);

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Sizes {
    pub nq: c_int,
    pub nv: c_int,
    pub nu: c_int,
    pub nbody: c_int,
    pub ngeom: c_int,
    pub njnt: c_int,
    pub nsensor: c_int,
    pub nmesh: c_int,
    pub nhfield: c_int,
    pub ntendon: c_int,
    pub nstate: c_int,
    pub timestep: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Body {
    pub mass: f64,
    pub com: [f64; 3],
    pub root: c_int,
    pub dofs: c_int,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Geom {
    pub kind: c_int,
    pub body: c_int,
    pub group: c_int,
    pub data: c_int,
    pub size: [f64; 3],
    pub pos: [f64; 3],
    pub quat: [f64; 4],
    pub rgba: [f32; 4],
}

#[repr(C)]
pub struct Mesh {
    pub vertices: c_int,
    pub normals: c_int,
    pub faces: c_int,
    pub vertex: *const f32,
    pub normal: *const f32,
    pub face: *const c_int,
    pub face_normal: *const c_int,
}

#[repr(C)]
pub struct Terrain {
    pub rows: c_int,
    pub columns: c_int,
    pub size: [f64; 3],
    pub data: *const f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Tendon {
    pub group: c_int,
    pub radius: f64,
    pub rgba: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Joint {
    pub kind: c_int,
    pub body: c_int,
    pub qpos: c_int,
    pub dof: c_int,
    pub limited: c_int,
    pub range: [f64; 2],
}

/// Los campos de [`sim_core::Channel`], con la magnitud como número.
#[repr(C)]
pub struct Channel {
    pub quantity: c_int,
    pub index: c_int,
    pub first: c_int,
    pub len: c_int,
}

/// Tipos de objeto con nombre, en el orden que espera `sb_name`.
#[repr(C)]
#[derive(Clone, Copy)]
pub enum Named {
    Body,
    Joint,
    Sensor,
    Actuator,
}

#[repr(C)]
pub struct View {
    pub geom_pos: *const f64,
    pub geom_mat: *const f64,
    pub tendon_first: *const c_int,
    pub tendon_points: *const c_int,
    pub point_object: *const c_int,
    pub point: *const f64,
    pub com: [f64; 3],
    pub velocity: [f64; 3],
    pub potential: f64,
    pub kinetic: f64,
    pub contacts: c_int,
}

/// Componentes del estado, en el orden que espera `sb_state_component`.
#[repr(C)]
#[derive(Clone, Copy)]
pub enum Component {
    Position,
    Velocity,
    Control,
    Wrench,
}

pub const STAGE_NONE: c_int = 0;
pub const STAGE_VELOCITY: c_int = 2;
/// En `point_object`: una polea, que corta el recorrido del tendón.
pub const PULLEY: c_int = -2;
pub const JOINT_FREE: c_int = 0;
pub const JOINT_BALL: c_int = 1;
pub const JOINT_SLIDE: c_int = 2;
pub const JOINT_HINGE: c_int = 3;

unsafe extern "C" {
    pub fn sb_init();
    pub fn sb_load_xml(path: *const c_char, error: *mut c_char, size: c_int) -> *mut Model;
    pub fn sb_load_buffer(buffer: *const c_void, size: i64) -> *mut Model;
    pub fn sb_model_size(m: *const Model) -> i64;
    pub fn sb_model_save(m: *const Model, buffer: *mut c_void, size: i64);
    pub fn sb_free_model(m: *mut Model);
    pub fn sb_set_timestep(m: *mut Model, dt: f64);
    pub fn sb_sizes(m: *const Model, out: *mut Sizes);
    pub fn sb_body(m: *const Model, i: c_int, out: *mut Body);
    pub fn sb_geom(m: *const Model, i: c_int, out: *mut Geom);
    pub fn sb_mesh(m: *const Model, i: c_int, out: *mut Mesh);
    pub fn sb_terrain(m: *const Model, i: c_int, out: *mut Terrain);
    pub fn sb_tendon(m: *const Model, i: c_int, out: *mut Tendon);
    pub fn sb_joint(m: *const Model, i: c_int, out: *mut Joint);
    pub fn sb_actuator_range(m: *const Model, i: c_int, range: *mut f64) -> c_int;
    pub fn sb_sensor_len(m: *const Model, i: c_int) -> c_int;
    pub fn sb_name(m: *const Model, kind: Named, i: c_int) -> *const c_char;
    pub fn sb_keyframe(m: *const Model, name: *const c_char) -> c_int;
    pub fn sb_batch(
        m: *const Model,
        worlds: c_int,
        threads: c_int,
        error: *mut c_char,
        size: c_int,
    ) -> *mut Batch;
    pub fn sb_state_component(b: *mut Batch, which: Component, size: *mut c_int) -> *mut f64;
    pub fn sb_unstable(b: *mut Batch, world: c_int) -> c_int;
    pub fn sb_clear_warnings(b: *mut Batch, world: c_int);
    pub fn sb_read(
        b: *mut Batch,
        channels: *const Channel,
        count: c_int,
        width: c_int,
        out: *mut f32,
    ) -> c_int;
    pub fn sb_view_new(m: *const Model) -> *mut Data;
    pub fn sb_view_free(d: *mut Data);
    pub fn sb_view_update(b: *mut Batch, world: c_int, d: *mut Data, out: *mut View);

    pub fn sb_spec_load(path: *const c_char, error: *mut c_char, size: c_int) -> *mut Spec;
    pub fn sb_spec_free(s: *mut Spec);
    pub fn sb_spec_error(s: *mut Spec) -> *const c_char;
    pub fn sb_spec_compile(s: *mut Spec) -> *mut Model;
    pub fn sb_spec_has_bodies(s: *mut Spec) -> c_int;
    pub fn sb_spec_needed(s: *mut Spec) -> *const c_char;
    pub fn sb_spec_clear_world(s: *mut Spec) -> c_int;
    pub fn sb_spec_attach(
        parent: *mut Spec,
        child: *mut Spec,
        prefix: *const c_char,
        pos: *const f64,
    ) -> c_int;

    pub fn mjb_expand(
        b: *mut Batch,
        name: *const c_char,
        size: *mut c_int,
        element: *mut c_int,
    ) -> *mut c_void;
    pub fn mjb_setConst(b: *mut Batch, ids: *const c_int, count: c_int) -> c_int;
    pub fn mjb_deleteBatch(b: *mut Batch);
    pub fn mjb_state(b: *mut Batch) -> *mut f64;
    pub fn mjb_step(
        b: *mut Batch,
        ids: *const c_int,
        nid: c_int,
        nstep: c_int,
        stage: c_int,
    ) -> c_int;
    pub fn mjb_forward(b: *mut Batch, ids: *const c_int, nid: c_int, stage: c_int) -> c_int;
    pub fn mjb_reset(
        b: *mut Batch,
        ids: *const c_int,
        nid: c_int,
        key: *const c_int,
        stage: c_int,
    ) -> c_int;
    pub fn mjb_status(b: *const Batch) -> *const c_int;
    pub fn mjb_error(b: *const Batch, sim: c_int) -> *const c_char;
    pub fn mjb_output(
        b: *mut Batch,
        name: *const c_char,
        size: *mut c_int,
        elemsize: *mut c_int,
    ) -> *mut c_void;
    pub fn mj_versionString() -> *const c_char;
}
