//! Perfil vertical y perturbaciones longitudinales compartidas por las formas de un mundo.
use std::f64::consts::TAU;

use anyhow::{Result, ensure};
use glam::Vec3;
use sim_core::{LayerContext, Params, rng};

#[derive(Default)]
pub(super) struct Weather {
    exponent: f32,
    reference: f32,
    direction: Vec3,
    decay: f64,
    innovation: f64,
    amplitude: f64,
    probability: f64,
    duration: f64,
    states: Vec<State>,
}

#[derive(Default, Clone, Copy)]
struct State {
    noise: f64,
    remaining: f64,
}

impl Weather {
    pub fn new(params: &Params, mean: Vec3, dt: f64, worlds: usize) -> Result<Self> {
        let reference = params.number("altura") as f32;
        let length = params.number("escala");
        let duration = params.number("duracion");
        ensure!(
            reference > 0. && length > 0. && duration > 0.,
            "altura, escala y duracion deben ser positivas"
        );
        let sigma = params.number("turbulencia");
        let amplitude = params.number("rafaga");
        let rate = params.number("frecuencia");
        // Muestreo exacto del filtro longitudinal de Dryden con velocidad de
        // transporte fija. El mínimo mantiene la fluctuación en aire en calma.
        let x = dt * f64::from(mean.length().max(1.0)) / length;
        let active = sigma > 0. || (amplitude > 0. && rate > 0.);
        Ok(Self {
            exponent: params.number("exponente") as f32,
            reference,
            direction: mean.try_normalize().unwrap_or(Vec3::X),
            decay: (-x).exp(),
            innovation: sigma * (-(-2. * x).exp_m1()).sqrt(),
            amplitude,
            probability: -(-dt * rate).exp_m1(),
            duration,
            states: vec![State::default(); if active { worlds } else { 0 }],
        })
    }

    pub fn advance(&mut self, ctx: &LayerContext) {
        for (i, s) in self.states.iter_mut().enumerate() {
            let uniform = |stream| {
                (1. + rng::symmetric(ctx.seed, &[0x5649454e544f, i as u64, ctx.tick, stream])) * 0.5
            };
            if self.innovation > 0. {
                let normal = (-2. * (-uniform(0)).ln_1p()).sqrt() * (TAU * uniform(1)).cos();
                s.noise = self.decay * s.noise + self.innovation * normal;
            }
            s.remaining = (s.remaining - ctx.dt).max(0.);
            if s.remaining == 0. && self.amplitude > 0. && uniform(2) < self.probability {
                s.remaining = self.duration;
            }
        }
    }

    pub fn disturbance(&self, world: usize) -> Vec3 {
        let Some(s) = self.states.get(world) else { return Vec3::ZERO };
        let pulse = 0.5 * self.amplitude * (1. - (TAU * s.remaining / self.duration).cos());
        self.direction * (s.noise + pulse) as f32
    }

    pub fn velocity(&self, mean: Vec3, z: f32, extra: Vec3) -> Vec3 {
        let base = if self.exponent == 0. {
            mean
        } else {
            mean * (z.max(0.) / self.reference).powf(self.exponent)
        };
        if self.states.is_empty() { base } else { base + extra }
    }

    pub fn reset(&mut self) {
        self.states.fill(State::default());
    }
    pub fn restart(&mut self, i: usize) {
        if let Some(s) = self.states.get_mut(i) {
            *s = State::default();
        }
    }

    pub fn save(&self) -> Vec<u8> {
        self.states.iter().flat_map(|s| [s.noise, s.remaining]).flat_map(f64::to_le_bytes).collect()
    }

    pub fn restore(&mut self, data: &[u8]) -> Result<()> {
        ensure!(data.len() == 16 * self.states.len(), "tamaño incorrecto del estado del viento");
        let mut states = Vec::with_capacity(self.states.len());
        for &[a, b] in data.as_chunks::<8>().0.as_chunks::<2>().0 {
            let noise = f64::from_le_bytes(a);
            let remaining = f64::from_le_bytes(b);
            ensure!(
                noise.is_finite() && (0.0..=self.duration).contains(&remaining),
                "estado del viento inválido"
            );
            states.push(State { noise, remaining });
        }
        self.states = states;
        Ok(())
    }
}
