//! Capa base sobre MuJoCo en CPU.
//!
//! Usa la API por lotes de la librería oficial a través de un puente en C
//! (`csrc/bridge.c`), que evita depender en Rust de la disposición en memoria de las
//! estructuras de MuJoCo. Todo el código `unsafe` del motor está en este crate, salvo el
//! límite de CPU de `sim-lab`.

mod ffi;
mod mesh;
mod scene;

pub use scene::Added;

use std::{
    ffi::{CStr, CString, c_char, c_int},
    path::Path,
    ptr::{self, NonNull},
    sync::Once,
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use ffi::{Component, Named};
use glam::{DQuat, DVec3};
use sim_core::{
    Actuator, Body, BodyBatch, Channel, Geom, Joint, JointKind, Quantity, RigidBackend, RigidInfo,
    Segment, Sensor, Shape, Tendon, Variation, WorldView, WrenchBatch, rng,
};

const VARIATION_STREAM: u64 = 0x7661_7269_6163;

/// Versión de la librería cargada. Los estados guardados dependen de ella.
pub fn mujoco_version() -> String {
    // SAFETY: devuelve una cadena estática terminada en cero.
    unsafe { CStr::from_ptr(ffi::mj_versionString()) }.to_string_lossy().into_owned()
}

/// Modelo compilado, todavía sin mundos.
pub struct Model(NonNull<ffi::Model>);

// SAFETY: es un bloque de memoria con un único dueño y sin afinidad a un hilo.
unsafe impl Send for Model {}

impl Drop for Model {
    fn drop(&mut self) {
        // SAFETY: el puntero lo creó MuJoCo y nadie más lo libera.
        unsafe { ffi::sb_free_model(self.0.as_ptr()) }
    }
}

impl Model {
    /// Compila un modelo en formato MJCF o URDF.
    pub fn from_file(path: &Path) -> Result<Self> {
        init();
        let c_path = model_path(path)?;
        let mut error = [0 as c_char; 1024];
        // SAFETY: la ruta termina en cero y el búfer de error tiene el tamaño indicado.
        let model =
            unsafe { ffi::sb_load_xml(c_path.as_ptr(), error.as_mut_ptr(), error.len() as c_int) };
        NonNull::new(model)
            .map(Self)
            .ok_or_else(|| anyhow!("{}: {}", path.display(), message(&error)))
    }

    /// Recupera un modelo guardado con [`blob`](Self::blob) por la misma versión de MuJoCo.
    pub fn from_blob(blob: &[u8]) -> Result<Self> {
        init();
        // SAFETY: el largo corresponde al búfer. MuJoCo valida la cabecera y devuelve nulo si falla.
        let model = unsafe { ffi::sb_load_buffer(blob.as_ptr().cast(), blob.len() as i64) };
        NonNull::new(model).map(Self).with_context(|| {
            format!("el modelo guardado no es compatible con MuJoCo {}", mujoco_version())
        })
    }

    /// Modelo compilado en el formato binario de MuJoCo.
    pub fn blob(&self) -> Vec<u8> {
        // SAFETY: el búfer tiene el tamaño que informa el propio modelo.
        unsafe {
            let size = ffi::sb_model_size(self.0.as_ptr());
            let mut blob = vec![0u8; size as usize];
            ffi::sb_model_save(self.0.as_ptr(), blob.as_mut_ptr().cast(), size);
            blob
        }
    }

    /// Duración de un paso, en segundos.
    pub fn timestep(&self) -> f64 {
        self.sizes().timestep
    }

    /// Reemplaza la duración del paso que define el modelo.
    pub fn set_timestep(&mut self, dt: f64) -> Result<()> {
        ensure!(dt.is_finite() && dt > 0.0, "el paso de tiempo debe ser positivo");
        // SAFETY: puntero válido y acceso exclusivo.
        unsafe { ffi::sb_set_timestep(self.0.as_ptr(), dt) };
        Ok(())
    }

    fn sizes(&self) -> ffi::Sizes {
        let mut sizes = ffi::Sizes::default();
        // SAFETY: puntero válido.
        unsafe { ffi::sb_sizes(self.0.as_ptr(), &mut sizes) };
        sizes
    }
}

/// Mundos en lote que comparten un modelo.
pub struct Mujoco {
    batch: NonNull<ffi::Batch>,
    scratch: NonNull<ffi::Data>,
    model: Model,
    sizes: ffi::Sizes,
    info: RigidInfo,
    keyframe: c_int,
    joints: Vec<ffi::Joint>,
    roots: Vec<usize>,
    /// Por mundo, cuánto se multiplicó la masa del modelo.
    mass: Vec<f32>,
    tracked: Option<Tracked>,
}

/// Campos que MuJoCo copia tras cada llamada, y su versión compacta para las capas.
struct Tracked {
    com: *const f64,
    rotation: *const f64,
    velocity: *const f64,
    subtree: *const f64,
    bodies: BodyBatch,
}

// SAFETY: el lote coordina sus propios hilos y todo acceso pasa por `&mut self`.
unsafe impl Send for Mujoco {}

impl Drop for Mujoco {
    fn drop(&mut self) {
        // SAFETY: ambos punteros son propios. El modelo se libera después.
        unsafe {
            ffi::sb_view_free(self.scratch.as_ptr());
            ffi::mjb_deleteBatch(self.batch.as_ptr());
        }
    }
}

impl Mujoco {
    /// Escala masa e inercia juntas y los coeficientes de fricción por mundo.
    /// Se usa al crear el lote. La descripción y el modelo guardado siguen siendo nominales, y
    /// las capas reciben el factor de cada mundo en [`BodyBatch::mass`].
    pub fn with_physics(mut self, mass: &[f64], friction: &[f64]) -> Result<Self> {
        let worlds = self.info.worlds;
        for factors in [mass, friction] {
            ensure!(
                factors.len() == worlds && factors.iter().all(|v| v.is_finite() && *v > 0.0),
                "se requiere un factor positivo y finito por mundo"
            );
        }
        let batch = self.batch.as_ptr();
        for (name, factors) in
            [(c"body_mass", mass), (c"body_inertia", mass), (c"geom_friction", friction)]
        {
            if factors.iter().all(|&x| x == 1.0) {
                continue;
            }
            let (mut width, mut size) = (0, 0);
            // SAFETY: nombre de campo válido y dos enteros para las dimensiones.
            let data = unsafe { ffi::mjb_expand(batch, name.as_ptr(), &mut width, &mut size) };
            ensure!(
                !data.is_null() && width > 0 && size as usize == size_of::<f64>(),
                "MuJoCo no pudo variar {name:?}"
            );
            // SAFETY: mjb_expand entrega worlds filas de width elementos. El lote
            // es exclusivo y la vista termina antes de expandir el próximo campo.
            let rows = unsafe {
                std::slice::from_raw_parts_mut(data.cast::<f64>(), worlds * width as usize)
            };
            for (row, factor) in rows.chunks_exact_mut(width as usize).zip(factors) {
                for value in row {
                    *value *= factor;
                    ensure!(value.is_finite(), "factor fuera de rango");
                }
            }
        }
        // SAFETY: índice nulo selecciona todos los mundos del lote.
        self.check(unsafe { ffi::mjb_setConst(batch, ptr::null(), 0) })?;
        self.mass = mass.iter().map(|&factor| factor as f32).collect();
        if let Some(tracked) = &mut self.tracked {
            tracked.bodies.mass.clone_from(&self.mass);
        }
        Ok(self)
    }

    /// Crea `worlds` mundos. Con `threads` en cero usa todos los hilos disponibles.
    pub fn new(
        model: Model,
        worlds: usize,
        threads: usize,
        keyframe: Option<&str>,
    ) -> Result<Self> {
        ensure!(worlds > 0, "hace falta al menos un mundo");
        let available = std::thread::available_parallelism().map_or(1, usize::from);
        let threads = if threads == 0 { available } else { threads }.min(worlds);
        let sizes = model.sizes();
        let raw = model.0.as_ptr();

        let keyframe = match keyframe {
            None => -1,
            Some(name) => {
                let c_name = CString::new(name)?;
                // SAFETY: punteros válidos.
                let id = unsafe { ffi::sb_keyframe(raw, c_name.as_ptr()) };
                ensure!(id >= 0, "el modelo no define la pose \"{name}\"");
                id
            }
        };

        let mut error = [0 as c_char; 1024];
        // SAFETY: el lote guarda su propia copia del modelo.
        let batch = unsafe {
            ffi::sb_batch(
                raw,
                c_int::try_from(worlds)?,
                c_int::try_from(threads)?,
                error.as_mut_ptr(),
                error.len() as c_int,
            )
        };
        let batch = NonNull::new(batch)
            .ok_or_else(|| anyhow!("no se pudieron crear los mundos: {}", message(&error)))?;
        // SAFETY: modelo válido.
        let Some(scratch) = NonNull::new(unsafe { ffi::sb_view_new(raw) }) else {
            // SAFETY: recién creado y sin otros dueños.
            unsafe { ffi::mjb_deleteBatch(batch.as_ptr()) };
            bail!("memoria insuficiente");
        };

        let (info, roots) = describe(&model, &sizes, worlds);
        let joints = (0..sizes.njnt)
            .map(|i| {
                let mut joint = ffi::Joint::default();
                // SAFETY: índice dentro de rango.
                unsafe { ffi::sb_joint(raw, i, &mut joint) };
                joint
            })
            .collect();
        let mass = vec![1.0; worlds];
        let tracked = None;
        Ok(Self { batch, scratch, model, sizes, info, keyframe, joints, roots, mass, tracked })
    }

    fn state(&self) -> &[f64] {
        let len = self.info.worlds * self.sizes.nstate as usize;
        // SAFETY: MuJoCo garantiza `mundos × nstate` valores, vivos mientras exista el lote.
        unsafe { std::slice::from_raw_parts(ffi::mjb_state(self.batch.as_ptr()), len) }
    }

    /// Recorre un componente del estado, con una fila por mundo.
    fn component(&mut self, which: Component, mut write: impl FnMut(usize, &mut [f64])) {
        let mut size = 0;
        // SAFETY: devuelve la primera fila. Las siguientes están a `nstate` valores.
        let first = unsafe { ffi::sb_state_component(self.batch.as_ptr(), which, &mut size) };
        if first.is_null() || size == 0 {
            return;
        }
        for world in 0..self.info.worlds {
            // SAFETY: dentro del bloque de estados, y con acceso exclusivo.
            let row = unsafe {
                std::slice::from_raw_parts_mut(
                    first.add(world * self.sizes.nstate as usize),
                    size as usize,
                )
            };
            write(world, row);
        }
    }

    fn stage(&self) -> c_int {
        if self.tracked.is_some() { ffi::STAGE_VELOCITY } else { ffi::STAGE_NONE }
    }

    fn check(&self, failed: c_int) -> Result<()> {
        if failed == 0 {
            return Ok(());
        }
        // SAFETY: un estado por mundo, y mensajes terminados en cero.
        let (world, text) = unsafe {
            let status =
                std::slice::from_raw_parts(ffi::mjb_status(self.batch.as_ptr()), self.info.worlds);
            let world = status.iter().position(|&s| s != 0).unwrap_or(0);
            (world, CStr::from_ptr(ffi::mjb_error(self.batch.as_ptr(), world as c_int)))
        };
        bail!("MuJoCo falló en {failed} mundos. Mundo {world}: {}", text.to_string_lossy())
    }

    fn all(&self) -> Vec<c_int> {
        (0..self.info.worlds as c_int).collect()
    }

    /// Recalcula lo que depende del estado tras modificar a mano esos mundos.
    fn refresh(&mut self, ids: &[c_int]) -> Result<()> {
        if self.tracked.is_some() {
            // SAFETY: índices válidos.
            let failed = unsafe {
                ffi::mjb_forward(
                    self.batch.as_ptr(),
                    ids.as_ptr(),
                    ids.len() as c_int,
                    ffi::STAGE_VELOCITY,
                )
            };
            self.check(failed)?;
            self.collect();
        }
        Ok(())
    }

    fn collect(&mut self) {
        let Some(tracked) = &mut self.tracked else { return };
        let bodies = self.sizes.nbody as usize;
        let out = &mut tracked.bodies;
        // SAFETY: `mjb_output` reserva `mundos × cuerpos × ancho` valores por campo, y no
        // hay ninguna llamada a MuJoCo en curso que pueda estar escribiéndolos.
        let at = |field: *const f64, width: usize, i: usize| unsafe {
            std::slice::from_raw_parts(field.add(i * width), width)
        };
        for i in 0..self.info.worlds * bodies {
            let root = i - i % bodies + self.roots[i % bodies];
            let com = DVec3::from_slice(at(tracked.com, 3, i));
            // MuJoCo expresa la velocidad respecto del centro de masa del árbol completo.
            let velocity = at(tracked.velocity, 6, i);
            let angular = DVec3::from_slice(&velocity[..3]);
            let arm = com - DVec3::from_slice(at(tracked.subtree, 3, root));
            let linear = DVec3::from_slice(&velocity[3..]) + angular.cross(arm);
            let q = at(tracked.rotation, 4, i);
            out.com[i] = com.as_vec3().into();
            out.linear[i] = linear.as_vec3().into();
            out.angular[i] = angular.as_vec3().into();
            out.rotation[i] = [q[0] as f32, q[1] as f32, q[2] as f32, q[3] as f32];
        }
    }
}

impl RigidBackend for Mujoco {
    fn info(&self) -> &RigidInfo {
        &self.info
    }

    fn reset(&mut self, seed: u64, variation: &Variation) -> Result<()> {
        for world in 0..self.info.worlds {
            // SAFETY: índice dentro de rango.
            unsafe { ffi::sb_clear_warnings(self.batch.as_ptr(), world as c_int) };
        }
        let starts: Vec<_> = (0..self.info.worlds).map(|world| (world, 0)).collect();
        self.restart(&starts, seed, variation)
    }

    fn restart(&mut self, starts: &[(usize, u64)], seed: u64, variation: &Variation) -> Result<()> {
        debug_assert!(starts.is_sorted());
        let ids: Vec<c_int> = starts.iter().map(|&(world, _)| world as c_int).collect();
        let keys = vec![self.keyframe; ids.len()];
        // SAFETY: un índice válido y una pose por mundo.
        let failed = unsafe {
            ffi::mjb_reset(
                self.batch.as_ptr(),
                ids.as_ptr(),
                ids.len() as c_int,
                keys.as_ptr(),
                ffi::STAGE_NONE,
            )
        };
        self.check(failed)?;

        // Las articulaciones libres y esféricas usan cuaterniones: no admiten sumar ruido.
        // Los cuerpos sueltos se corren aparte, sin girarlos.
        let one =
            |joint: &&ffi::Joint| joint.kind == ffi::JOINT_HINGE || joint.kind == ffi::JOINT_SLIDE;
        let one: Vec<_> = self.joints.iter().filter(one).collect();
        let mut position: Vec<_> =
            one.iter().map(|joint| (joint.qpos as usize, variation.position)).collect();
        for &(joint, reach) in &variation.objects {
            let first = self.joints[joint].qpos as usize;
            position.extend(reach.iter().enumerate().map(|(axis, reach)| (first + axis, *reach)));
        }
        let velocity: Vec<_> =
            one.iter().map(|joint| (joint.dof as usize, variation.velocity)).collect();
        for (component, stream, changes) in
            [(Component::Position, 0, position), (Component::Velocity, 1, velocity)]
        {
            if changes.iter().all(|(_, amplitude)| *amplitude == 0.0) {
                continue;
            }
            self.component(component, |world, row| {
                let Ok(found) = starts.binary_search_by_key(&world, |start| start.0) else {
                    return;
                };
                let attempt = starts[found].1;
                for &(index, amplitude) in &changes {
                    let key = [VARIATION_STREAM, stream, world as u64, index as u64, attempt];
                    // El primer intento es el mismo que sin intentos.
                    let key = if attempt == 0 { &key[..4] } else { &key };
                    row[index] += amplitude * rng::symmetric(seed, key);
                }
            });
        }
        self.refresh(&ids)
    }

    fn step(&mut self, ticks: u32) -> Result<()> {
        // SAFETY: `ids` nulo significa todos los mundos.
        let failed = unsafe {
            ffi::mjb_step(
                self.batch.as_ptr(),
                ptr::null(),
                0,
                c_int::try_from(ticks)?,
                self.stage(),
            )
        };
        self.check(failed)?;
        self.collect();
        Ok(())
    }

    fn track_bodies(&mut self) -> Result<()> {
        if self.tracked.is_some() {
            return Ok(());
        }
        let register = |name: &CStr| {
            let (mut size, mut element) = (0, 0);
            // SAFETY: nombre terminado en cero.
            let field = unsafe {
                ffi::mjb_output(self.batch.as_ptr(), name.as_ptr(), &mut size, &mut element)
            };
            ensure!(!field.is_null() && element == 8, "MuJoCo no ofrece el campo {name:?}");
            Ok(field.cast_const().cast::<f64>())
        };
        self.tracked = Some(Tracked {
            com: register(c"xipos")?,
            rotation: register(c"xquat")?,
            velocity: register(c"cvel")?,
            subtree: register(c"subtree_com")?,
            bodies: BodyBatch {
                mass: self.mass.clone(),
                ..BodyBatch::new(self.info.worlds, self.sizes.nbody as usize)
            },
        });
        self.refresh(&self.all())
    }

    fn bodies(&self) -> &BodyBatch {
        &self.tracked.as_ref().expect("falta llamar a track_bodies").bodies
    }

    fn read(&mut self, channels: &[Channel], out: &mut [f32]) -> Result<()> {
        let width: usize = channels.iter().map(|c| c.len).sum();
        assert_eq!(out.len(), self.info.worlds * width);
        assert!(channels.iter().all(|c| c.quantity != Quantity::Measure), "no es del motor");
        let channels: Vec<_> = channels
            .iter()
            .map(|c| ffi::Channel {
                quantity: c.quantity as c_int,
                index: c.index as c_int,
                first: c.first as c_int,
                len: c.len as c_int,
            })
            .collect();
        // SAFETY: `out` tiene `mundos × width` valores y cada mundo escribe solo en su fila.
        // Los canales salen de la descripción de este mismo modelo.
        let failed = unsafe {
            ffi::sb_read(
                self.batch.as_ptr(),
                channels.as_ptr(),
                c_int::try_from(channels.len())?,
                c_int::try_from(width)?,
                out.as_mut_ptr(),
            )
        };
        self.check(failed)
    }

    fn set_controls(&mut self, controls: &[f32]) {
        let actuators = self.sizes.nu as usize;
        assert_eq!(controls.len(), self.info.worlds * actuators);
        self.component(Component::Control, |world, row| {
            for (value, &control) in row.iter_mut().zip(&controls[world * actuators..]) {
                *value = control as f64;
            }
        });
    }

    fn set_wrenches(&mut self, wrench: &WrenchBatch) {
        let bodies = self.sizes.nbody as usize;
        assert_eq!(wrench.values.len(), self.info.worlds * bodies);
        self.component(Component::Wrench, |world, row| {
            let source = wrench.values[world * bodies..].iter().flatten();
            for (value, &force) in row.iter_mut().zip(source) {
                *value = force as f64;
            }
        });
    }

    fn save(&self) -> Vec<f64> {
        self.state().to_vec()
    }

    fn restore(&mut self, state: &[f64]) -> Result<()> {
        ensure!(
            state.len() == self.state().len(),
            "el estado tiene otra cantidad de mundos o de articulaciones"
        );
        // SAFETY: mismo largo, comprobado arriba, y acceso exclusivo.
        unsafe {
            ptr::copy_nonoverlapping(
                state.as_ptr(),
                ffi::mjb_state(self.batch.as_ptr()),
                state.len(),
            );
        }
        for world in 0..self.info.worlds {
            // SAFETY: índice dentro de rango.
            unsafe { ffi::sb_clear_warnings(self.batch.as_ptr(), world as c_int) };
        }
        self.refresh(&self.all())
    }

    fn model_blob(&self) -> Vec<u8> {
        self.model.blob()
    }

    fn view(&mut self, world: usize, out: &mut WorldView) {
        assert!(world < self.info.worlds);
        let geoms = self.sizes.ngeom as usize;
        let mut view = std::mem::MaybeUninit::uninit();
        // SAFETY: el puente rellena todos los campos. Los punteros apuntan a `scratch` y se
        // leen antes de volver a usarlo.
        unsafe {
            ffi::sb_view_update(
                self.batch.as_ptr(),
                world as c_int,
                self.scratch.as_ptr(),
                view.as_mut_ptr(),
            );
            let view = view.assume_init();
            let positions = std::slice::from_raw_parts(view.geom_pos, geoms * 3);
            let rotations = std::slice::from_raw_parts(view.geom_mat, geoms * 9);
            out.world = world;
            out.positions.clear();
            out.positions.extend(
                positions.as_chunks::<3>().0.iter().map(|p| std::array::from_fn(|i| p[i] as f32)),
            );
            out.rotations.clear();
            out.rotations.extend(
                rotations.as_chunks::<9>().0.iter().map(|r| std::array::from_fn(|i| r[i] as f32)),
            );
            out.tendons.clear();
            for (tendon, _) in self.info.tendons.iter().enumerate().filter(|(_, t)| t.visible) {
                let first = *view.tendon_first.add(tendon) as usize;
                let count = *view.tendon_points.add(tendon) as usize;
                if count == 0 {
                    continue;
                }
                let objects = std::slice::from_raw_parts(view.point_object.add(first), count);
                let points = std::slice::from_raw_parts(view.point.add(first * 3), count * 3);
                let points = points.as_chunks::<3>().0;
                for (objects, ends) in objects.windows(2).zip(points.windows(2)) {
                    if !objects.contains(&ffi::PULLEY) {
                        let ends = [ends[0], ends[1]].map(|p| p.map(|x| x as f32));
                        out.tendons.push(Segment { tendon, ends });
                    }
                }
            }
            out.com = view.com;
            out.velocity = view.velocity;
            out.potential_energy = view.potential;
            out.kinetic_energy = view.kinetic;
            out.contacts = view.contacts as usize;
        }
    }

    fn unstable_worlds(&self) -> usize {
        (0..self.info.worlds)
            // SAFETY: índice dentro de rango.
            .filter(|&w| unsafe { ffi::sb_unstable(self.batch.as_ptr(), w as c_int) } > 0)
            .count()
    }
}

fn init() {
    static INIT: Once = Once::new();
    // SAFETY: fija un manejador global una sola vez, antes de cualquier otro uso.
    INIT.call_once(|| unsafe { ffi::sb_init() });
}

/// La ruta de un modelo como la espera MuJoCo.
fn model_path(path: &Path) -> Result<CString> {
    ensure!(path.is_file(), "no existe el modelo {}", path.display());
    let text = path.to_str().context("la ruta del modelo no es UTF-8")?;
    // Windows antepone \\?\ a las rutas completas, y MuJoCo no lo entiende.
    Ok(CString::new(text.strip_prefix(r"\\?\").unwrap_or(text))?)
}

fn message(buffer: &[c_char]) -> String {
    let bytes: Vec<u8> = buffer.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    String::from_utf8_lossy(&bytes).trim().to_owned()
}

/// Traduce el modelo a la descripción propia. Devuelve también la raíz de cada cuerpo.
fn describe(model: &Model, sizes: &ffi::Sizes, worlds: usize) -> (RigidInfo, Vec<usize>) {
    let raw = model.0.as_ptr();
    // Los nombres son opcionales en el modelo. Sin nombre se usa el número de orden.
    let name = |kind: Named, i: c_int| {
        // SAFETY: índice dentro de rango. Es nulo si no tiene nombre.
        let name = unsafe { ffi::sb_name(raw, kind, i) };
        match name.is_null() {
            true => i.to_string(),
            // SAFETY: cadena del modelo, terminada en cero.
            false => unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned(),
        }
    };
    let bodies: Vec<ffi::Body> = (0..sizes.nbody)
        .map(|i| {
            let mut body = ffi::Body::default();
            // SAFETY: índice dentro de rango.
            unsafe { ffi::sb_body(raw, i, &mut body) };
            body
        })
        .collect();
    let geoms = (0..sizes.ngeom)
        .map(|i| {
            let mut geom = ffi::Geom::default();
            // SAFETY: índice dentro de rango.
            unsafe { ffi::sb_geom(raw, i, &mut geom) };
            let body = geom.body as usize;
            let offset = DVec3::from(geom.pos) - DVec3::from(bodies[body].com);
            let [w, x, y, z] = geom.quat;
            let shape = shape(&geom, sizes);
            let size = match shape {
                Shape::Terrain(_) => mesh::terrain_size(raw, geom.data),
                _ => DVec3::from(geom.size).as_vec3().into(),
            };
            let q = DQuat::from_xyzw(x, y, z, w).normalize().as_quat();
            Geom {
                shape,
                body,
                size,
                color: geom.rgba,
                offset: offset.as_vec3().into(),
                rotation: [q.w, q.x, q.y, q.z],
                visible: visible(geom.group, geom.rgba),
            }
        })
        .collect();
    let actuators = (0..sizes.nu)
        .map(|i| {
            let mut range = [0.0; 2];
            // SAFETY: índice dentro de rango.
            let limited = unsafe { ffi::sb_actuator_range(raw, i, range.as_mut_ptr()) } != 0;
            Actuator { name: name(Named::Actuator, i), range: limited.then_some(range) }
        })
        .collect();
    let joints = (0..sizes.njnt)
        .map(|i| {
            let mut joint = ffi::Joint::default();
            // SAFETY: índice dentro de rango.
            unsafe { ffi::sb_joint(raw, i, &mut joint) };
            Joint {
                name: name(Named::Joint, i),
                body: joint.body as usize,
                kind: match joint.kind {
                    ffi::JOINT_FREE => JointKind::Free,
                    ffi::JOINT_BALL => JointKind::Ball,
                    ffi::JOINT_SLIDE => JointKind::Slide,
                    _ => JointKind::Hinge,
                },
                range: (joint.limited != 0).then_some(joint.range),
            }
        })
        .collect();
    let sensors = (0..sizes.nsensor)
        .map(|i| Sensor {
            name: name(Named::Sensor, i),
            // SAFETY: índice dentro de rango.
            len: unsafe { ffi::sb_sensor_len(raw, i) } as usize,
        })
        .collect();
    let tendons = (0..sizes.ntendon)
        .map(|i| {
            let mut tendon = ffi::Tendon::default();
            // SAFETY: índice dentro de rango.
            unsafe { ffi::sb_tendon(raw, i, &mut tendon) };
            Tendon {
                radius: tendon.radius as f32,
                color: tendon.rgba,
                visible: visible(tendon.group, tendon.rgba),
            }
        })
        .collect();
    let info = RigidInfo {
        worlds,
        dt: sizes.timestep,
        bodies: (0..)
            .zip(&bodies)
            .map(|(i, b)| Body { name: name(Named::Body, i), mass: b.mass, movable: b.dofs > 0 })
            .collect(),
        geoms,
        meshes: mesh::read(raw, sizes),
        tendons,
        joints,
        sensors,
        actuators,
        measures: Vec::new(),
    };
    (info, bodies.iter().map(|b| b.root as usize).collect())
}

/// Convención de MuJoCo: del grupo 3 en adelante son auxiliares.
fn visible(group: c_int, color: [f32; 4]) -> bool {
    group < 3 && color[3] > 0.0
}

/// Los relieves van después de las mallas en la lista de superficies.
fn shape(geom: &ffi::Geom, sizes: &ffi::Sizes) -> Shape {
    match geom.kind {
        0 => Shape::Plane,
        1 if geom.data >= 0 => Shape::Terrain((sizes.nmesh + geom.data) as usize),
        2 => Shape::Sphere,
        3 => Shape::Capsule,
        4 => Shape::Ellipsoid,
        5 => Shape::Cylinder,
        6 => Shape::Box,
        // Las que se calculan con una función de distancia también traen su superficie.
        7 | 8 if geom.data >= 0 => Shape::Mesh(geom.data as usize),
        _ => Shape::Other,
    }
}
