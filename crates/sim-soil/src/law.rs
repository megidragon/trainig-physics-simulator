//! La ley 3D-RFT: qué fuerza opone un suelo granular a una placa pequeña que se mueve en él.
//!
//! Es la de Agarwal, Goldman y Kamrin, «Mechanistic framework for reduced-order models in soft
//! materials: application to three-dimensional granular intrusion», PNAS 120 (2023),
//! [arXiv 2205.14920](https://arxiv.org/abs/2205.14920). Los números de ecuación son los del
//! artículo, y la tabla S3 está en su información suplementaria.

use glam::{Vec3, Vec3A};

/// Aceleración de la gravedad con la que se calibró la ley, en m/s².
const GRAVITY: f32 = 9.81;

/// Coeficientes de `f₁`, `f₂` y `f₃`: la tabla S3, en su orden.
#[rustfmt::skip]
const COEFFICIENTS: [Vec3A; 20] = [
    Vec3A::new( 0.00212, -0.06796, -0.02634), // 1
    Vec3A::new(-0.02320, -0.10941, -0.03436), // p₁
    Vec3A::new(-0.20890,  0.04725,  0.45256), // p₂
    Vec3A::new(-0.43083, -0.06914,  0.00835), // p₃
    Vec3A::new(-0.00259, -0.05835,  0.02553), // p₁²
    Vec3A::new( 0.48872, -0.65880, -1.31290), // p₂²
    Vec3A::new(-0.00415, -0.11985, -0.05532), // p₃²
    Vec3A::new( 0.07204, -0.25739,  0.06790), // p₁·p₂
    Vec3A::new(-0.02750, -0.26834, -0.16404), // p₂·p₃
    Vec3A::new(-0.08772,  0.02692,  0.02287), // p₃·p₁
    Vec3A::new( 0.01992, -0.00736,  0.02927), // p₁³
    Vec3A::new(-0.45961,  0.63758,  0.95406), // p₂³
    Vec3A::new( 0.40799,  0.08997, -0.00131), // p₃³
    Vec3A::new(-0.10107,  0.21069, -0.11028), // p₁·p₂²
    Vec3A::new(-0.06576,  0.04748,  0.01487), // p₂·p₁²
    Vec3A::new( 0.05664,  0.20406, -0.02730), // p₂·p₃²
    Vec3A::new(-0.09269,  0.18519,  0.10911), // p₃·p₂²
    Vec3A::new( 0.01892,  0.04934, -0.04097), // p₃·p₁²
    Vec3A::new( 0.01033,  0.13527,  0.07881), // p₁·p₃²
    Vec3A::new( 0.15120, -0.33207, -0.27519), // p₁·p₂·p₃
];

/// Un suelo seco y sin cohesión, como la arena.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grains {
    /// Resistencia `ξₙ`, en N/m³: cuánto crece la presión con cada metro de profundidad.
    pub strength: f32,
    /// Mayor cociente entre la fuerza que roza una superficie y la que la aprieta.
    pub friction: f32,
}

impl Grains {
    /// `density` en kg/m³ y con los huecos incluidos. `internal` es la fricción entre granos,
    /// la tangente del ángulo de reposo, y `surface` la que tienen con el cuerpo.
    pub fn new(density: f32, internal: f32, surface: f32) -> Self {
        // El ajuste de la figura S4, hecho entre 0 y 0,9.
        let factor = internal * (89.0 + internal * (-386.0 + internal * 894.0));
        Self {
            strength: density * GRAVITY * factor,
            // Si la superficie es más áspera que el suelo, se desliza grano contra grano.
            friction: surface.min(internal),
        }
    }

    /// Fuerza por unidad de área y de profundidad, en N/m³, sobre una placa que mira hacia
    /// `normal` y se mueve hacia `direction`. Todos los vectores son unitarios, en los ejes que
    /// se quiera: `up` dice hacia dónde queda arriba.
    ///
    /// Solo resiste la cara que avanza: la que se aleja de los granos no recibe nada.
    pub fn stress(&self, normal: Vec3, direction: Vec3, up: Vec3) -> Vec3 {
        let ahead = normal.dot(direction);
        if ahead < 0.0 {
            return Vec3::ZERO;
        }
        // La ley describe la placa, no la cara: usa la normal que mira hacia abajo.
        let rise = normal.dot(up);
        let side = if rise < 0.0 { 1.0 } else { -1.0 };
        // Ecuación 7, con los productos de la 9.
        let [f1, f2, f3] = fit(-direction.dot(up), rise.abs(), side * ahead);
        let generic = side * f1 * normal + f2 * direction - f3 * up;
        // Ecuación 5: los granos empujan sin tirar, y rozan hasta donde da la fricción.
        let outward = generic.dot(normal);
        let push = (-outward).max(0.0);
        let rub = (generic - outward * normal).clamp_length_max(self.friction * push);
        self.strength * (rub - push * normal)
    }
}

/// Los tres polinomios de grado 3 en `p₁ = ĝ·v̂`, `p₂ = ĝ·n̂` y `p₃ = n̂·v̂`.
fn fit(a: f32, b: f32, c: f32) -> [f32; 3] {
    #[rustfmt::skip]
    let terms = [
        1.0, a, b, c, a * a, b * b, c * c, a * b, b * c, c * a,
        a * a * a, b * b * b, c * c * c, a * b * b, b * a * a,
        b * c * c, c * b * b, c * a * a, a * c * c, a * b * c,
    ];
    let mut sum = Vec3A::ZERO;
    for (term, row) in terms.into_iter().zip(COEFFICIENTS) {
        sum += term * row;
    }
    sum.to_array()
}
