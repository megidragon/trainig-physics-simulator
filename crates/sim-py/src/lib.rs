//! El simulador, desde Python.
//!
//! Cada llamada avanza **todos** los mundos: nunca se cruza la frontera mundo por mundo. Lo
//! que sienten llega en un único arreglo de NumPy, que usa la memoria del simulador sin
//! copiarla. Cómo instalarlo y cuánto cuesta está en `docs/investigacion/03-aprendizaje.md`.
#![cfg(unix)]

mod batch;
mod environment;

use std::{
    path::PathBuf,
    sync::{Mutex, PoisonError},
};

use batch::{Batch, Options};
use numpy::{
    AllowTypeChange, PyArray1, PyArray2, PyArrayLike2, PyArrayMethods, PyUntypedArrayMethods,
};
use pyo3::{
    exceptions::{PyRuntimeError, PyValueError},
    prelude::*,
    types::{PyDict, PySlice},
};
use sim_core::RigidInfo;
use sim_lab::machine;

/// Todos los mundos de un experimento, movidos desde Python.
///
/// experiment: archivo de experimentos/, o el de un módulo: "autor/modulo:pieza". No se usan
///     su control, porque los motores los mueve quien llama, ni sus intentos: ningún mundo
///     vuelve a empezar solo.
/// reads: canales que se quieren sentir, con los nombres de `simulador-cli --canales`. Sin
///     indicarlo, todos.
/// worlds, seed, threads: reemplazan los del experimento.
/// ticks: pasos de física por cada llamada a step().
#[pyclass(module = "sim_py")]
struct Simulator {
    /// Solo para poder compartirlo entre hilos: nunca hay dos esperándolo.
    batch: Mutex<Batch>,
    observations: Py<PyArray2<f32>>,
}

#[pymethods]
impl Simulator {
    #[new]
    #[pyo3(signature = (experiment, reads=None, *, worlds=None, seed=None, threads=None, ticks=1))]
    fn new(
        py: Python,
        experiment: PathBuf,
        reads: Option<Vec<String>>,
        worlds: Option<usize>,
        seed: Option<u64>,
        threads: Option<usize>,
        ticks: u32,
    ) -> PyResult<Self> {
        let batch = py.detach(|| {
            machine::apply_local_settings(".".as_ref())?;
            Batch::open(&experiment, reads, Options { worlds, seed, threads, ticks })
        });
        let mut batch = batch.map_err(|e| PyValueError::new_err(format!("{e:#}")))?;
        let observations = sense(py, &mut batch)?;
        Ok(Self { batch: Mutex::new(batch), observations })
    }

    /// Avanza todos los mundos y devuelve lo que sienten después.
    ///
    /// commands: una fila por mundo y una columna por motor. Valen hasta que se cambien. Sin
    /// indicarlo, siguen las últimas.
    ///
    /// Cada llamada devuelve un arreglo nuevo: los anteriores no cambian.
    #[pyo3(signature = (commands=None))]
    fn step<'py>(
        &mut self,
        py: Python<'py>,
        commands: Option<PyArrayLike2<'py, f32, AllowTypeChange>>,
    ) -> PyResult<Bound<'py, PyArray2<f32>>> {
        let batch = self.batch.get_mut().unwrap_or_else(PoisonError::into_inner);
        if let Some(commands) = commands {
            let expected = [batch.info().worlds, batch.info().actuators.len()];
            if commands.shape() != expected {
                return Err(PyValueError::new_err(format!(
                    "se esperaban órdenes de {} mundos × {} motores, y llegaron de {:?}",
                    expected[0],
                    expected[1],
                    commands.shape()
                )));
            }
            // Recorre por filas aunque el arreglo esté guardado por columnas.
            batch
                .command(commands.as_array().iter())
                .map_err(|e| PyValueError::new_err(format!("{e:#}")))?;
        }
        py.detach(|| batch.step()).map_err(failure)?;
        self.observations = sense(py, batch)?;
        Ok(self.observations.bind(py).clone())
    }

    /// Lo que siente cada mundo ahora: una fila por mundo. Es lo que devolvió step().
    #[getter]
    fn observations<'py>(&self, py: Python<'py>) -> Bound<'py, PyArray2<f32>> {
        self.observations.bind(py).clone()
    }

    /// Qué columnas de observations ocupa cada canal: {nombre: slice}, en orden.
    #[getter]
    fn columns<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let columns = PyDict::new(py);
        for (name, range) in &self.batch().columns {
            columns.set_item(name, PySlice::new(py, range.start as _, range.end as _, 1))?;
        }
        Ok(columns)
    }

    /// Los motores, en el orden de las órdenes: {nombre: (mínimo, máximo)}, o None si no
    /// tiene límite.
    #[getter]
    fn motors<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        motors(py, self.batch().info())
    }

    /// Cantidad de mundos.
    #[getter]
    fn worlds(&self) -> usize {
        self.batch().info().worlds
    }

    /// Duración de un tick, en segundos.
    #[getter]
    fn dt(&self) -> f64 {
        self.batch().info().dt
    }

    /// Ticks dados desde el inicio.
    #[getter]
    fn tick(&self) -> u64 {
        self.batch().tick()
    }

    /// Mundos que en algún momento dieron valores inválidos.
    #[getter]
    fn unstable_worlds(&self) -> usize {
        self.batch().unstable_worlds()
    }

    /// Guarda el estado de todos los mundos y devuelve el archivo. Se abre con el panel o la
    /// consola, donde los motores siguen con la última orden.
    #[pyo3(signature = (name, folder=PathBuf::from("estados")))]
    fn save(&mut self, py: Python, name: &str, folder: PathBuf) -> PyResult<PathBuf> {
        let batch = self.batch.get_mut().unwrap_or_else(PoisonError::into_inner);
        py.detach(|| batch.save(name, folder)).map_err(failure)
    }
}

impl Simulator {
    fn batch(&self) -> std::sync::MutexGuard<'_, Batch> {
        self.batch.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn motors<'py>(py: Python<'py>, info: &RigidInfo) -> PyResult<Bound<'py, PyDict>> {
    let motors = PyDict::new(py);
    for motor in &info.actuators {
        motors.set_item(&motor.name, motor.range.map(|[low, high]| (low, high)))?;
    }
    Ok(motors)
}

/// NumPy pasa a ser el dueño de la memoria, sin copiarla.
fn sense(py: Python, batch: &mut Batch) -> PyResult<Py<PyArray2<f32>>> {
    let values = py.detach(|| batch.sense()).map_err(failure)?;
    let shape = [batch.info().worlds, batch.width];
    Ok(PyArray1::from_vec(py, values).reshape(shape)?.unbind())
}

fn failure(error: anyhow::Error) -> PyErr {
    PyRuntimeError::new_err(format!("{error:#}"))
}

/// El simulador, desde Python.
#[pymodule]
fn sim_py(module: &Bound<PyModule>) -> PyResult<()> {
    module.add_class::<environment::Environment>()?;
    module.add_class::<Simulator>()
}
