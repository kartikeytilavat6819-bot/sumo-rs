//! Port of VISSIM 2027 Simulation.dll Wiedemann-74 threshold helpers
//! (decompiled, not original source).
//!
//! Recovered addresses:
//! - `0x180043c60`: W74-specific slot 10, returns two threshold values.
//! - `0x180042260`: shared W74/W99 minimum-threshold helper.
//! - `0x1800422b0`: shared W74/W99 distance formula.

/// First and second threshold values produced by `0x180043c60`.
///
/// `rt` is the reaction time selected by the caller (0.5 when the model's
/// override flag is clear, otherwise the stored reaction time). `speed` is the
/// speed term compared against 1.4.
pub fn reaction_time_thresholds(rt: f64, speed: f64) -> (f64, f64) {
    // 0x180043c60 selects rt as 0.5 or the stored reaction time before this.
    let first = rt * 0.4;
    let mut second = first;
    if 1.4 <= speed {
        second = first + 0.5 + speed * 0.1;
    }
    (first, second)
}

/// Minimum-threshold helper from `0x180042260`.
pub fn min_threshold(rt: f64, speed: f64) -> f64 {
    let d_var2 = 1.4 - rt * 0.75;
    let mut d_var1 = speed.abs() * 0.5;
    if d_var2 <= d_var1 {
        d_var1 = d_var2;
    }
    d_var1
}

/// Distance formula from `0x1800422b0`.
///
/// `a` is unused by the recovered body (it corresponds to the leading
/// parameter slot). The semantic name of that slot is not recovered.
pub fn distance_formula(a: f64, b: f64, c: f64, d: f64) -> f64 {
    let _ = a;
    // Both decompiled branches call sqrt; negative input therefore yields NaN.
    let c = c.sqrt();
    c * 3.5 + b + b + d + 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaction_time_pair_matches_formula() {
        let (first, second) = reaction_time_thresholds(0.5, 2.0);
        assert!((first - 0.2).abs() < 1e-12);
        assert!((second - 0.9).abs() < 1e-12);
    }

    #[test]
    fn min_threshold_matches_formula() {
        let value = min_threshold(0.5, 4.0);
        assert!((value - 1.025).abs() < 1e-12);
    }

    #[test]
    fn distance_formula_matches_recovered_expression() {
        let value = distance_formula(2.0, 3.0, 9.0, 4.0);
        assert!((value - 21.5).abs() < 1e-12);
    }
}
