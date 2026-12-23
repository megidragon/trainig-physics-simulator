//! Varios modelos unidos en una sola escena.

use std::{
    ffi::{CStr, CString, c_char, c_int},
    path::Path,
    ptr::NonNull,
};

use anyhow::{Context, Result, anyhow, bail, ensure};

use crate::{Model, ffi, init, message, model_path};

/// Un modelo que se agrega a otro.
#[derive(Clone, Copy, Debug)]
pub struct Added<'a> {
    pub path: &'a Path,
    /// Va delante de todos sus nombres, con una barra. Distinto en cada uno.
    pub name: &'a str,
    /// Dónde queda su origen, en metros.
    pub position: [f64; 3],
    /// Si trae lo que tiene fijo al mundo: suelo, paredes, luces. Si no, solo sus cuerpos.
    pub surroundings: bool,
}

impl Model {
    /// Une otros modelos a uno principal, que conserva sus nombres y va primero. Su tick, su
    /// gravedad y sus demás opciones valen para todos. Sin `surroundings` pierde lo que tiene
    /// fijo al mundo.
    pub fn from_scene(main: &Path, surroundings: bool, added: &[Added]) -> Result<Self> {
        init();
        let scene = Description::load(main)?;
        if !surroundings {
            scene.clear_world().with_context(|| main.display().to_string())?;
        }
        for piece in added {
            let of = || format!("en {}, {}", piece.name, piece.path.display());
            let other = Description::load(piece.path)?;
            if !piece.surroundings {
                ensure!(
                    other.has_bodies(),
                    "{}: no tiene cuerpos, solo lo que está fijo al mundo. Para usarlo, indique \
                     entorno = \"reemplaza\" o \"suma\"",
                    of()
                );
                other.clear_world().with_context(of)?;
            }
            scene.attach(other, piece.name, piece.position).with_context(of)?;
        }
        scene.compile().map_err(|error| {
            // MuJoCo no dice de qué archivo es el problema. Si uno falla también solo, es ese.
            let paths = std::iter::once(main).chain(added.iter().map(|piece| piece.path));
            let alone = paths.filter_map(|path| Self::from_file(path).err()).next();
            alone.unwrap_or_else(|| error.context("al unir los modelos"))
        })
    }
}

/// Un modelo leído y sin compilar, que todavía se puede cambiar.
struct Description(NonNull<ffi::Spec>);

impl Drop for Description {
    fn drop(&mut self) {
        // SAFETY: el puntero lo creó MuJoCo y nadie más lo libera.
        unsafe { ffi::sb_spec_free(self.0.as_ptr()) }
    }
}

impl Description {
    fn load(path: &Path) -> Result<Self> {
        let c_path = model_path(path)?;
        let mut error = [0 as c_char; 1024];
        // SAFETY: la ruta termina en cero y el búfer de error tiene el tamaño indicado.
        let spec =
            unsafe { ffi::sb_spec_load(c_path.as_ptr(), error.as_mut_ptr(), error.len() as c_int) };
        NonNull::new(spec)
            .map(Self)
            .ok_or_else(|| anyhow!("{}: {}", path.display(), message(&error)))
    }

    fn has_bodies(&self) -> bool {
        // SAFETY: puntero válido.
        unsafe { ffi::sb_spec_has_bodies(self.0.as_ptr()) != 0 }
    }

    fn clear_world(&self) -> Result<()> {
        // SAFETY: puntero válido.
        let needed = unsafe { ffi::sb_spec_needed(self.0.as_ptr()) };
        if !needed.is_null() {
            // SAFETY: cadena terminada en cero, viva mientras no se modifique la descripción.
            let name = unsafe { CStr::from_ptr(needed) }.to_string_lossy();
            bail!(
                "un sensor o un tendón usa «{name}», que está fijo al mundo y habría que quitar. \
                 Con entorno = \"suma\" se conserva"
            );
        }
        // SAFETY: puntero válido, y nadie guarda referencias a lo que se borra.
        let failed = unsafe { ffi::sb_spec_clear_world(self.0.as_ptr()) };
        self.check(failed == 0)
    }

    fn attach(&self, other: Self, name: &str, position: [f64; 3]) -> Result<()> {
        let prefix = CString::new(format!("{name}/"))?;
        // SAFETY: punteros válidos y distintos. Se copia todo, así que `other` se suelta al salir.
        let failed = unsafe {
            ffi::sb_spec_attach(
                self.0.as_ptr(),
                other.0.as_ptr(),
                prefix.as_ptr(),
                position.as_ptr(),
            )
        };
        self.check(failed == 0)
    }

    fn compile(&self) -> Result<Model> {
        // SAFETY: puntero válido. El modelo no depende de la descripción.
        let model = unsafe { ffi::sb_spec_compile(self.0.as_ptr()) };
        self.check(!model.is_null())?;
        NonNull::new(model).map(Model).context("memoria insuficiente")
    }

    fn check(&self, done: bool) -> Result<()> {
        if done {
            return Ok(());
        }
        // SAFETY: cadena terminada en cero, viva mientras no se modifique la descripción.
        let text = unsafe { CStr::from_ptr(ffi::sb_spec_error(self.0.as_ptr())) };
        Err(anyhow!("{}", text.to_string_lossy().trim().to_owned()))
    }
}
