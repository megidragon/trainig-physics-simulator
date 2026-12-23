use crate::{
    batch::{Options, load},
    failure, motors,
};
use numpy::{
    AllowTypeChange, PyArray1, PyArray2, PyArrayLike1, PyArrayLike2, PyArrayMethods,
    PyUntypedArrayMethods,
};
use pyo3::{exceptions::PyValueError, prelude::*, types::PyDict};
use sim_lab::machine;
use std::{
    path::PathBuf,
    sync::{Mutex, PoisonError},
};

type Matrix = Py<PyArray2<f32>>;
type Transition = (Matrix, Py<PyArray1<f32>>, Py<PyArray1<bool>>, Py<PyArray1<bool>>, Matrix);

/// Entrenamiento por lotes. El límite se cuenta en llamadas a step.
#[pyclass(module = "sim_py")]
pub struct Environment {
    inner: Mutex<sim_env::Environment>,
    #[pyo3(get)]
    worlds: usize,
    motors: Py<PyDict>,
}

fn matrix(py: Python, values: Vec<f32>, n: usize) -> PyResult<Matrix> {
    let width = values.len() / n;
    Ok(PyArray1::from_vec(py, values).reshape([n, width])?.unbind())
}

#[pymethods]
impl Environment {
    #[new]
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(experiment,reads,*,limit,worlds=None,seed=None,threads=None,ticks=1,mass=None,friction=None))]
    fn new(
        py: Python,
        experiment: PathBuf,
        reads: Vec<String>,
        limit: u64,
        worlds: Option<usize>,
        seed: Option<u64>,
        threads: Option<usize>,
        ticks: u32,
        mass: Option<Vec<f64>>,
        friction: Option<Vec<f64>>,
    ) -> PyResult<Self> {
        let inner = py
            .detach(|| -> anyhow::Result<_> {
                machine::apply_local_settings(".".as_ref())?;
                let options = Options { worlds, seed, threads, ticks };
                let (catalog, e) = load(&experiment, &options)?;
                sim_env::Environment::new(e, &catalog, &reads, ticks, limit, mass, friction)
            })
            .map_err(|e| PyValueError::new_err(format!("{e:#}")))?;
        Ok(Self {
            worlds: inner.info().worlds,
            motors: motors(py, inner.info())?.unbind(),
            inner: Mutex::new(inner),
        })
    }

    /// Los motores, en el orden de las órdenes, como en Simulator: {nombre: (mínimo, máximo)}.
    #[getter]
    fn motors<'py>(&self, py: Python<'py>) -> Bound<'py, PyDict> {
        self.motors.bind(py).clone()
    }

    /// Vuelve al comienzo en todos los mundos y devuelve lo que sienten.
    fn reset(&mut self, py: Python) -> PyResult<Matrix> {
        let inner = self.inner.get_mut().unwrap_or_else(PoisonError::into_inner);
        matrix(py, py.detach(|| inner.reset()).map_err(failure)?, self.worlds)
    }

    /// evaluate recibe la matriz final y devuelve recompensas y fallos, un vector de cada uno.
    /// Devuelve observaciones, recompensas, fallos, cortes por tiempo y observaciones finales.
    fn step<'py>(
        &mut self,
        py: Python<'py>,
        commands: PyArrayLike2<'py, f32, AllowTypeChange>,
        evaluate: &Bound<'py, PyAny>,
    ) -> PyResult<Transition> {
        if commands.shape() != [self.worlds, self.motors.bind(py).len()] {
            return Err(PyValueError::new_err(
                "se necesita una fila por mundo y una columna por motor",
            ));
        }
        let actions = commands.as_array().iter().copied().collect::<Vec<_>>();
        let inner = self.inner.get_mut().unwrap_or_else(PoisonError::into_inner);
        let last =
            matrix(py, py.detach(|| inner.advance(&actions)).map_err(failure)?, self.worlds)?;
        let result = evaluate.call1((last.bind(py),))?;
        let (rewards, failed) = result
            .extract::<(PyArrayLike1<f32, AllowTypeChange>, PyArrayLike1<bool, AllowTypeChange>)>(
            )?;
        let values = rewards.as_array().iter().copied().collect();
        let flags = failed.as_array().iter().copied().collect();
        let out = py.detach(|| inner.finish(values, flags)).map_err(failure)?;
        let next = if out.terminated.iter().chain(&out.truncated).any(|&v| v) {
            matrix(py, py.detach(|| inner.observe()).map_err(failure)?, self.worlds)?
        } else {
            last.clone_ref(py)
        };
        Ok((
            next,
            PyArray1::from_vec(py, out.rewards).unbind(),
            PyArray1::from_vec(py, out.terminated).unbind(),
            PyArray1::from_vec(py, out.truncated).unbind(),
            last,
        ))
    }
}
