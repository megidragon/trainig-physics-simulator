//! Aleatoriedad sin estado: cada valor se obtiene de una clave.
//!
//! Al no haber un generador que avance, el resultado no depende del orden en que
//! se calculan los mundos, activar una capa no altera los números que recibe otra,
//! y no hay nada que guardar en un estado. En GPU funciona igual.

/// Mezcla la semilla con una clave (SplitMix64).
pub fn hash(seed: u64, key: &[u64]) -> u64 {
    let mut h = mix(seed);
    for &k in key {
        h = mix(h ^ mix(k));
    }
    h
}

/// Valor uniforme en `[-1, 1)`.
pub fn symmetric(seed: u64, key: &[u64]) -> f64 {
    let unit = (hash(seed, key) >> 11) as f64 / (1u64 << 53) as f64;
    2.0 * unit - 1.0
}

fn mix(value: u64) -> u64 {
    let mut z = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_and_key_dependent() {
        let n = 100_000;
        let values: Vec<f64> = (0..n).map(|i| symmetric(7, &[i])).collect();
        let mean = values.iter().sum::<f64>() / n as f64;
        let variance = values.iter().map(|v| v * v).sum::<f64>() / n as f64;
        assert!(values.iter().all(|v| (-1.0..1.0).contains(v)));
        assert!(mean.abs() < 0.01, "media {mean}");
        assert!((variance - 1.0 / 3.0).abs() < 0.01, "varianza {variance}");
        assert_ne!(hash(1, &[2, 3]), hash(1, &[3, 2]));
        assert_ne!(hash(1, &[2]), hash(2, &[2]));
    }
}
