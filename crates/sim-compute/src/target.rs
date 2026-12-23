//! Dónde se ejecutan las cuentas, y cómo se guardan allí sus datos.

use std::{fmt, marker::PhantomData, panic};

use anyhow::{Context, Result, anyhow, bail, ensure};
use bytemuck::Pod;
use cubecl::{
    Device,
    device::{DeviceUnavailable, WgpuDeviceKind},
    future::block_on,
    prelude::*,
    server::Handle,
};

/// Dónde se ejecutan las cuentas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// El procesador, con esta cantidad de hilos.
    Cpu(usize),
    /// La mejor GPU que ofrezca Vulkan.
    Vulkan,
    /// La primera GPU de NVIDIA.
    Cuda,
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cpu(threads) => write!(f, "CPU con {threads} hilos"),
            Self::Vulkan => f.write_str("Vulkan"),
            Self::Cuda => f.write_str("CUDA"),
        }
    }
}

/// Un destino listo para usar. Clonarlo no lo vuelve a abrir.
#[derive(Clone)]
pub struct Compute {
    pub(crate) client: Client,
    target: Target,
}

impl Compute {
    /// Abre el destino y ejecuta en él una cuenta de prueba.
    pub fn open(target: Target) -> Result<Self> {
        let device = match target {
            Target::Cpu(_) => Device::cpu(),
            Target::Vulkan => Device::vulkan(WgpuDeviceKind::default()),
            Target::Cuda => Device::cuda(0),
        }
        .map_err(|error| anyhow!(explain(target, error)))?;

        let opened = panic::catch_unwind(|| {
            let compute = Self { client: device.client(), target };
            compute.probe().map(|()| compute)
        });
        let compute = opened
            .map_err(|_| anyhow!(STOPPED))
            .flatten()
            .with_context(|| format!("no se pudo usar {target}"))?;

        if let Target::Cpu(threads) = target {
            let most = compute.client.properties().hardware.max_units_per_cube as usize;
            ensure!(
                (1..=most).contains(&threads),
                "se pidieron {threads} hilos y en este equipo pueden ser entre 1 y {most}"
            );
        }
        Ok(compute)
    }

    pub fn target(&self) -> Target {
        self.target
    }

    /// Espera a que termine todo lo pedido. Leer un resultado ya espera por su cuenta.
    pub fn wait(&self) -> Result<()> {
        block_on(self.client.sync()).with_context(|| format!("falló una cuenta en {}", self.target))
    }

    fn probe(&self) -> Result<()> {
        let out = Buffer::new(self, &[0.0f32; 64])?;
        // SAFETY: el kernel solo escribe dentro del arreglo que recibe.
        unsafe {
            halves::launch_unchecked(
                &self.client,
                CubeCount::new_1d(64),
                CubeDim::new_1d(1),
                out.arg(),
            );
        }
        let expected = (0..64).map(|i| i as f32 / 2.0);
        ensure!(out.read(self)?.into_iter().eq(expected), "la cuenta de prueba dio otra cosa");
        Ok(())
    }
}

#[cube(launch_unchecked)]
fn halves(out: &mut [f32]) {
    if ABSOLUTE_POS < out.len() {
        out[ABSOLUTE_POS] = ABSOLUTE_POS as f32 * 0.5;
    }
}

/// CubeCL entra en pánico si el controlador falla al arrancar o si no puede traducir un kernel.
const STOPPED: &str = if cfg!(all(windows, target_env = "gnu")) {
    "CubeCL se detuvo. Si el motivo fue «Expected type», al ejecutable le falta la opción del \
     enlazador que explica crates/sim-compute/build.rs"
} else {
    "CubeCL se detuvo"
};

/// Por qué no está el destino, y qué hacer.
fn explain(target: Target, error: DeviceUnavailable) -> String {
    let how = match (target, error) {
        (_, DeviceUnavailable::NotLinked(_)) => {
            "este ejecutable no incluye ese modo. En Windows hay que compilarlo con las \
             herramientas de Visual Studio (x86_64-pc-windows-msvc)"
        }
        (Target::Cuda, _) => "no se encontró una GPU de NVIDIA con su controlador",
        _ => "no se encontró ninguna GPU. Revisa que su controlador incluya Vulkan",
    };
    format!("no se puede usar {target}: {how}")
}

/// Un arreglo en la memoria del destino.
pub(crate) struct Buffer<T> {
    handle: Handle,
    len: usize,
    kind: PhantomData<T>,
}

impl<T: Pod> Buffer<T> {
    pub fn new(compute: &Compute, values: &[T]) -> Result<Self> {
        let bytes: &[u8] = bytemuck::cast_slice(values);
        let most = compute.client.properties().memory.max_page_size;
        ensure!(
            bytes.len() as u64 <= most,
            "hacen falta {} MB seguidos y {} admite hasta {}: usa menos mundos o celdas más grandes",
            bytes.len() >> 20,
            compute.target,
            most >> 20
        );
        let handle = compute.client.create_from_slice(bytes);
        Ok(Self { handle, len: values.len(), kind: PhantomData })
    }

    /// Para un kernel que lo ve como `&[T]` o `&mut [T]`.
    pub fn arg(&self) -> BufferArg {
        self.arg_as::<T>()
    }

    /// Para un kernel que lo ve como un arreglo de otro tipo.
    pub fn arg_as<U: Pod>(&self) -> BufferArg {
        let len = self.len * size_of::<T>() / size_of::<U>();
        // SAFETY: `handle` se creó con `len` elementos de tamaño `T`.
        unsafe { BufferArg::from_raw_parts(self.handle.clone(), len) }
    }

    pub fn read(&self, compute: &Compute) -> Result<Vec<T>> {
        match compute.client.read_one(self.handle.clone()) {
            Ok(bytes) => Ok(bytemuck::pod_collect_to_vec(&bytes)),
            Err(error) => bail!("no se pudo leer el resultado de {}: {error}", compute.target),
        }
    }
}
