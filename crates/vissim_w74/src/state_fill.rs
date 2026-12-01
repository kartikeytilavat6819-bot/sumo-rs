//! Port of VISSIM 2027 Simulation.dll `FUN_180043190` (decompiled).
//!
//! Fills six doubles used by the W74 acceleration builders. The original
//! receives a vtable object `param_4` and calls its first slot as
//! `callback(param_3, param_4[2])`. Here that call is supplied as a Rust
//! closure receiving `param_4[2]`; `param_3` is captured by the caller.

/// Fill the six-double state array.
///
/// - `use_vehicle_class_params`: flag at `CDrivingBehavior + 0x250`.
/// - `vehicle_params`: doubles at `param_3 + 0x260` and `+ 0x268`.
/// - `state`: `param_5[0..5]`.
/// - `value_callback`: the indirect call through `param_4`.
/// - `callback_context`: `param_4[2]`.
pub fn fill_six_double_state(
    use_vehicle_class_params: bool,
    vehicle_params: (f64, f64),
    state: &[f64; 5],
    value_callback: impl Fn(f64) -> f64,
    callback_context: f64,
) -> [f64; 6] {
    let (first, second) = if use_vehicle_class_params {
        vehicle_params
    } else {
        (0.5, 0.5)
    };

    let callback_value = value_callback(callback_context);
    let base = state[2];

    let mut factor = ((0.5 - second) + 2.0) * state[3];
    let mut d_var2 = 2.0;
    if 2.0 <= factor {
        d_var2 = factor;
    }

    let mut d_var3 =
        (state[0] - base) / (callback_value.abs() * 0.5 + (first + 1.0 + second) * 20.0);
    d_var3 = d_var3 * d_var3;

    factor = (base + d_var2) * state[4];

    let mut out = [0.0; 6];
    out[0] = factor;
    out[1] = d_var3;
    out[2] = d_var3 * -2.0;
    out[3] = d_var3;
    out[4] = factor;
    out[5] = d_var3;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_parameters_match_decompiled_branch() {
        let state = [10.0, 0.0, 4.0, 2.0, 3.0];
        let out = fill_six_double_state(false, (0.0, 0.0), &state, |_| 6.0, 0.0);
        let d_var3 = (6.0_f64 / 43.0) * (6.0_f64 / 43.0);
        assert!((out[0] - 24.0).abs() < 1e-12);
        assert!((out[4] - 24.0).abs() < 1e-12);
        assert!((out[1] - d_var3).abs() < 1e-12);
        assert!((out[2] - d_var3 * -2.0).abs() < 1e-12);
        assert!((out[3] - d_var3).abs() < 1e-12);
        assert!((out[5] - d_var3).abs() < 1e-12);
    }

    #[test]
    fn vehicle_class_parameters_replace_the_defaults() {
        let state = [10.0, 0.0, 4.0, 2.0, 3.0];
        let out = fill_six_double_state(true, (1.5, 0.25), &state, |x| x + 4.0, 2.0);
        let d_var3 = (6.0_f64 / 58.0) * (6.0_f64 / 58.0);
        assert!((out[1] - d_var3).abs() < 1e-12);
        assert!((out[0] - (4.0 + 4.5) * 3.0).abs() < 1e-12);
    }
}
