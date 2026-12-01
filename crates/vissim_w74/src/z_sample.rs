//! Sampling of VISSIM's W74 `z`: normal(mean 0.5, stddev 0.15), clipped to [0, 1].
use crate::rng::Xoshiro256pp;

pub const Z_MEAN: f64 = 0.5;
pub const Z_STDDEV: f64 = 0.15;

/// Maps a standard-normal draw to the clipped W74 `z`.
pub fn z_from_standard_normal(n: f64) -> f64 {
    (Z_MEAN + Z_STDDEV * n).clamp(0.0, 1.0)
}

/// Draws one `z` (Box-Muller, consumes two uniforms per call).
pub fn sample_z(rng: &mut Xoshiro256pp) -> f64 {
    let mut u1 = rng.next_f64();
    while u1 <= 0.0 {
        u1 = rng.next_f64(); // ln(0) guard
    }
    let u2 = rng.next_f64();
    let n = (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos();
    z_from_standard_normal(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipping() {
        assert_eq!(z_from_standard_normal(10.0), 1.0);
        assert_eq!(z_from_standard_normal(-10.0), 0.0);
        assert_eq!(z_from_standard_normal(0.0), 0.5);
    }

    #[test]
    fn deterministic() {
        let mut a = Xoshiro256pp::from_seed(42);
        let mut b = Xoshiro256pp::from_seed(42);
        for _ in 0..100 {
            assert_eq!(sample_z(&mut a), sample_z(&mut b));
        }
    }

    #[test]
    fn in_range_and_centred() {
        let mut r = Xoshiro256pp::from_seed(7);
        let n = 10_000;
        let mut sum = 0.0;
        for _ in 0..n {
            let z = sample_z(&mut r);
            assert!((0.0..=1.0).contains(&z));
            sum += z;
        }
        assert!((sum / n as f64 - 0.5).abs() < 0.01);
    }
}
