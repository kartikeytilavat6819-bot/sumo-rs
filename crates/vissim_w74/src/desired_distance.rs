//! VISSIM Wiedemann-74 desired-distance formula.
//!
//! Recovered from the VISSIM 2025 manual, section 1.20.11.7:
//!   d = ax + (bx_add + bx_mult * z) * sqrt(v), v >= 0.1
//! z is in [0, 1], normally distributed around 0.5 with stddev 0.15.

/// Compute the desired distance `d` in metres.
///
/// `speed` is clamped to the documented minimum of 0.1 m/s before the square
/// root. `z` is supplied by the caller; this function does not sample it.
pub fn desired_distance(ax: f64, bx_add: f64, bx_mult: f64, z: f64, speed: f64) -> f64 {
    let v = if speed < 0.1 { 0.1 } else { speed };
    ax + (bx_add + bx_mult * z) * v.sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_manual_formula_at_normal_speed() {
        // 2 + (2 + 3*0.5) * sqrt(100) = 2 + 3.5*10 = 37
        assert_eq!(desired_distance(2.0, 2.0, 3.0, 0.5, 100.0), 37.0);
    }

    #[test]
    fn clamps_speed_to_documented_minimum() {
        // 2 + 3.5*sqrt(0.1)
        let expected = 2.0 + 3.5 * 0.1_f64.sqrt();
        assert!((desired_distance(2.0, 2.0, 3.0, 0.5, 0.0) - expected).abs() < 1e-12);
    }

    #[test]
    fn z_scales_the_speed_term() {
        assert_eq!(desired_distance(2.0, 2.0, 3.0, 0.0, 100.0), 22.0);
        assert_eq!(desired_distance(2.0, 2.0, 3.0, 1.0, 100.0), 52.0);
    }
}
