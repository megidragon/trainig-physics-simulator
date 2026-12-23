//! Descripción de las piezas que se pueden elegir: capas y controles.
//!
//! De una sola descripción salen la lectura del experimento, sus mensajes de error y los
//! controles del panel, así que agregar una pieza no obliga a tocar ninguno de ellos.

use std::{collections::BTreeMap, sync::Arc};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::RigidInfo;

/// Valor de un parámetro, tal como se escribe en el experimento.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    untagged,
    expecting = "se esperaba un número, una lista de números, un texto, true o false"
)]
pub enum Value {
    Switch(bool),
    Number(f64),
    List(Vec<f64>),
    Text(String),
}

impl From<f64> for Value {
    fn from(value: f64) -> Self {
        Value::Number(value)
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Value::Switch(value)
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Value::Text(value.to_owned())
    }
}

impl<const N: usize> From<[f64; N]> for Value {
    fn from(value: [f64; N]) -> Self {
        Value::List(value.into())
    }
}

/// Qué valores admite un parámetro.
#[derive(Clone, Debug, PartialEq)]
pub enum ParamKind {
    Number {
        min: Option<f64>,
        max: Option<f64>,
        integer: bool,
    },
    /// Un número por eje.
    Vector {
        len: usize,
    },
    /// Un número por motor. Si hay menos números que motores, se repiten.
    PerActuator,
    Choice {
        options: Vec<String>,
    },
    Switch,
    Text,
    /// Archivo. En un experimento se escribe relativo a su carpeta.
    File,
}

impl ParamKind {
    /// Número con cualquier valor.
    pub const ANY: Self = ParamKind::Number { min: None, max: None, integer: false };
    /// Número desde cero.
    pub const POSITIVE: Self = ParamKind::Number { min: Some(0.0), max: None, integer: false };
    /// Número de cero a uno.
    pub const FRACTION: Self = ParamKind::Number { min: Some(0.0), max: Some(1.0), integer: false };

    fn check(&self, value: &Value) -> Result<()> {
        match (self, value) {
            (ParamKind::Number { min, max, integer }, Value::Number(n)) => {
                ensure!(n.is_finite(), "debe ser un número finito");
                ensure!(!integer || n.fract() == 0.0, "debe ser un número entero");
                ensure!(min.is_none_or(|min| *n >= min), "no puede ser menor que {}", min.unwrap());
                ensure!(max.is_none_or(|max| *n <= max), "no puede ser mayor que {}", max.unwrap());
            }
            (ParamKind::Vector { len }, Value::List(list)) if list.len() == *len => {
                ensure!(list.iter().all(|n| n.is_finite()), "debe tener números finitos");
            }
            (ParamKind::PerActuator, Value::List(list)) => {
                ensure!(list.iter().all(|n| n.is_finite()), "debe tener números finitos");
            }
            (ParamKind::Choice { options }, Value::Text(text)) => {
                ensure!(options.contains(text), "debe ser una de: {}", options.join(", "));
            }
            (ParamKind::Switch, Value::Switch(_)) => {}
            (ParamKind::Text | ParamKind::File, Value::Text(text)) => {
                ensure!(!text.trim().is_empty(), "no puede estar vacío");
            }
            (ParamKind::Number { .. }, _) => bail!("debe ser un número"),
            (ParamKind::Vector { len }, _) => bail!("debe ser una lista de {len} números"),
            (ParamKind::PerActuator, _) => bail!("debe ser una lista de números"),
            (ParamKind::Choice { .. } | ParamKind::Text | ParamKind::File, _) => {
                bail!("debe ser un texto")
            }
            (ParamKind::Switch, _) => bail!("debe ser true o false"),
        }
        Ok(())
    }
}

/// Un valor que se puede configurar.
#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    /// Nombre en el experimento.
    pub id: String,
    /// Nombre en el panel.
    pub name: String,
    pub help: String,
    pub unit: String,
    pub kind: ParamKind,
    /// Sin él, el experimento está obligado a indicarlo.
    pub default: Option<Value>,
}

impl Param {
    /// Parámetro obligatorio, sin unidad ni ayuda.
    pub fn new(id: &str, name: &str, kind: ParamKind) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            help: String::new(),
            unit: String::new(),
            kind,
            default: None,
        }
    }

    pub fn default(mut self, value: impl Into<Value>) -> Self {
        self.default = Some(value.into());
        self
    }

    pub fn unit(mut self, unit: &str) -> Self {
        self.unit = unit.into();
        self
    }

    pub fn help(mut self, help: &str) -> Self {
        self.help = help.into();
        self
    }
}

/// Valores de una pieza, por identificador.
///
/// Los métodos que devuelven un tipo concreto son para quien construye la pieza, cuando
/// los valores ya pasaron por [`Spec::complete`]. Pedir uno que la descripción no declara,
/// o con otro tipo, es un error de programación y detiene el programa.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Params(BTreeMap<String, Value>);

impl Params {
    pub fn get(&self, id: &str) -> Option<&Value> {
        self.0.get(id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Value> {
        self.0.get_mut(id)
    }

    pub fn set(&mut self, id: &str, value: impl Into<Value>) {
        self.0.insert(id.to_owned(), value.into());
    }

    pub fn number(&self, id: &str) -> f64 {
        match self.get(id) {
            Some(Value::Number(n)) => *n,
            other => panic!("el parámetro {id} no es un número: {other:?}"),
        }
    }

    pub fn list(&self, id: &str) -> &[f64] {
        match self.get(id) {
            Some(Value::List(list)) => list,
            other => panic!("el parámetro {id} no es una lista: {other:?}"),
        }
    }

    pub fn vector<const N: usize>(&self, id: &str) -> [f64; N] {
        let list = self.list(id);
        list.try_into().unwrap_or_else(|_| panic!("el parámetro {id} no tiene {N} números"))
    }

    pub fn text(&self, id: &str) -> &str {
        match self.get(id) {
            Some(Value::Text(text)) => text,
            other => panic!("el parámetro {id} no es un texto: {other:?}"),
        }
    }

    pub fn switch(&self, id: &str) -> bool {
        match self.get(id) {
            Some(Value::Switch(on)) => *on,
            other => panic!("el parámetro {id} no es un interruptor: {other:?}"),
        }
    }
}

/// Qué es una pieza y qué se puede ajustar en ella.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    /// Identificador en el experimento. No cambia nunca.
    pub id: String,
    /// Nombre en el panel.
    pub name: String,
    pub help: String,
    pub params: Vec<Param>,
}

impl Spec {
    /// Valores por defecto. `None` si algún parámetro no lo tiene: solo un experimento
    /// puede darle un valor.
    pub fn defaults(&self) -> Option<Params> {
        let values = self.params.iter().map(|p| Some((p.id.clone(), p.default.clone()?)));
        values.collect::<Option<_>>().map(Params)
    }

    /// Comprueba los valores y agrega los que falten.
    pub fn complete(&self, params: &mut Params) -> Result<()> {
        if let Some(id) = params.0.keys().find(|id| self.params.iter().all(|p| p.id != **id)) {
            let known: Vec<_> = self.params.iter().map(|p| p.id.as_str()).collect();
            match known.is_empty() {
                true => bail!("{id} no existe: no admite parámetros"),
                false => bail!("{id} no existe. Admite: {}", known.join(", ")),
            }
        }
        for param in &self.params {
            match (params.get(&param.id), &param.default) {
                (Some(value), _) => param.kind.check(value).with_context(|| param.id.clone())?,
                (None, Some(default)) => params.set(&param.id, default.clone()),
                (None, None) => bail!("falta {}", param.id),
            }
        }
        Ok(())
    }

    fn check(&self) -> Result<()> {
        for (i, param) in self.params.iter().enumerate() {
            ensure!(!["usa", "tipo"].contains(&param.id.as_str()), "{} está reservado", param.id);
            ensure!(self.params[..i].iter().all(|p| p.id != param.id), "{} se repite", param.id);
            if let Some(default) = &param.default {
                param.kind.check(default).with_context(|| format!("{} por defecto", param.id))?;
            }
        }
        Ok(())
    }
}

type Build<T> = dyn Fn(&Params, &RigidInfo) -> Result<Box<T>> + Send + Sync;

/// Una pieza disponible: su descripción y cómo construirla.
///
/// `T` es una capa, `dyn Layer`, o un control, `dyn Controller`.
pub struct Kind<T: ?Sized> {
    spec: Spec,
    build: Arc<Build<T>>,
}

impl<T: ?Sized> Clone for Kind<T> {
    fn clone(&self) -> Self {
        Self { spec: self.spec.clone(), build: self.build.clone() }
    }
}

impl<T: ?Sized> Kind<T> {
    /// `build` recibe los valores ya comprobados y la descripción de la escena.
    pub fn new(
        spec: Spec,
        build: impl Fn(&Params, &RigidInfo) -> Result<Box<T>> + Send + Sync + 'static,
    ) -> Result<Self> {
        spec.check().with_context(|| format!("la descripción de {} no es válida", spec.id))?;
        Ok(Self { spec, build: Arc::new(build) })
    }

    pub fn spec(&self) -> &Spec {
        &self.spec
    }

    /// Construye la pieza. Los valores tienen que haber pasado por [`Spec::complete`].
    pub fn build(&self, params: &Params, info: &RigidInfo) -> Result<Box<T>> {
        (self.build)(params, info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> Spec {
        let modes = ParamKind::Choice { options: vec!["suave".into(), "brusco".into()] };
        let count = ParamKind::Number { min: Some(1.0), max: Some(9.0), integer: true };
        Spec {
            id: "prueba".into(),
            name: "Prueba".into(),
            help: String::new(),
            params: vec![
                Param::new("fuerza", "Fuerza", ParamKind::POSITIVE),
                Param::new("centro", "Centro", ParamKind::Vector { len: 2 }).default([0.0, 1.0]),
                Param::new("modo", "Modo", modes).default("suave"),
                Param::new("veces", "Veces", count).default(3.0),
                Param::new("activo", "Activo", ParamKind::Switch).default(true),
            ],
        }
    }

    fn complete(text: &str) -> Result<Params> {
        let mut params = serde_json::from_str(text)?;
        spec().complete(&mut params)?;
        Ok(params)
    }

    #[test]
    fn fills_the_missing_values() {
        let params = complete(r#"{"fuerza": 2, "modo": "brusco"}"#).unwrap();
        assert_eq!(params.number("fuerza"), 2.0);
        assert_eq!(params.vector("centro"), [0.0, 1.0]);
        assert_eq!(params.text("modo"), "brusco");
        assert_eq!(params.number("veces"), 3.0);
        assert!(params.switch("activo"));
        assert!(spec().defaults().is_none(), "fuerza no tiene valor por defecto");
    }

    #[test]
    fn explains_what_is_wrong() {
        for (text, expected) in [
            ("{}", "falta fuerza"),
            (r#"{"fuerza": -1}"#, "fuerza: no puede ser menor que 0"),
            (r#"{"fuerza": "mucha"}"#, "fuerza: debe ser un número"),
            (r#"{"fuerza": 1, "fuersa": 1}"#, "fuersa no existe. Admite: fuerza, centro"),
            (r#"{"fuerza": 1, "centro": [1]}"#, "centro: debe ser una lista de 2 números"),
            (r#"{"fuerza": 1, "modo": "raro"}"#, "modo: debe ser una de: suave, brusco"),
            (r#"{"fuerza": 1, "veces": 2.5}"#, "veces: debe ser un número entero"),
            (r#"{"fuerza": 1, "veces": 10}"#, "veces: no puede ser mayor que 9"),
            (r#"{"fuerza": 1, "activo": 1}"#, "activo: debe ser true o false"),
            (r#"{"fuerza": {}}"#, "se esperaba un número, una lista"),
        ] {
            let error = format!("{:#}", complete(text).unwrap_err());
            assert!(error.contains(expected), "{text}: {error}");
        }
        let mut params = Params::default();
        params.set("fuerza", f64::NAN);
        assert!(spec().complete(&mut params).is_err());
    }

    #[test]
    fn rejects_invalid_descriptions() {
        let kind = |change: &dyn Fn(&mut Spec)| {
            let mut spec = spec();
            change(&mut spec);
            Kind::<dyn crate::Layer>::new(spec, |_, _| unreachable!()).err()
        };
        assert!(kind(&|_| {}).is_none());
        assert!(kind(&|s| s.params[1].id = "usa".into()).is_some());
        assert!(kind(&|s| s.params[1].id = "fuerza".into()).is_some());
        assert!(kind(&|s| s.params[3].default = Some(Value::Number(0.0))).is_some());
    }
}
