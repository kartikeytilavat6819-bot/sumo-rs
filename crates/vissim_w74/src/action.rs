//! Port of VISSIM 2027 Simulation.dll Wiedemann-74 action-state selector
//! at 0x1800432e0 (decompiled, not original source).
//!
//! The numeric state mapping to VISSIM's published driving-state names is not
//! recovered; the raw codes are preserved.

/// Input state array read as `param_2` by the decompiled method.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActionStateInput {
    pub values: [f64; 6],
}

/// Threshold array read as `param_3` by the decompiled method.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActionThresholds {
    pub values: [f64; 6],
}

/// Translate `FUN_1800432e0`. Returns the raw state code 0..=4.
///
/// `speed_limit` is the double at `CDrivingBehavior + 0xa8`, read by the
/// original method's final branch.
pub fn action_state(
    input: &ActionStateInput,
    thresholds: &ActionThresholds,
    speed_limit: f64,
) -> u8 {
    let d = input.values[0];
    let dv = input.values[1];

    if d <= input.values[5] && -2.0 < dv {
        return 4;
    }
    if d <= thresholds.values[0] {
        if dv < thresholds.values[2] {
            return 1;
        }
        return if thresholds.values[3] <= dv { 3 } else { 2 };
    }
    if d <= thresholds.values[4] {
        let mut state = 3;
        if dv <= thresholds.values[1] && thresholds.values[1] != dv {
            state = 1;
        }
        return state;
    }
    if d < speed_limit && thresholds.values[5] <= dv {
        let mut state = 3;
        if dv < thresholds.values[1] {
            state = 1;
        }
        return state;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(d: f64, dv: f64, tail: f64) -> ActionStateInput {
        ActionStateInput {
            values: [d, dv, 0.0, 0.0, 0.0, tail],
        }
    }

    fn thresholds(values: [f64; 6]) -> ActionThresholds {
        ActionThresholds { values }
    }

    #[test]
    fn emergency_branch_returns_four() {
        assert_eq!(
            action_state(&input(0.0, 0.0, 1.0), &thresholds([0.0; 6]), 30.0),
            4
        );
    }

    #[test]
    fn first_distance_branch_selects_one_or_two_or_three() {
        let t = thresholds([10.0, 1.0, 1.0, 1.0, 20.0, 1.0]);
        assert_eq!(action_state(&input(5.0, 0.0, 0.0), &t, 30.0), 1);
        assert_eq!(action_state(&input(5.0, 2.0, 0.0), &t, 30.0), 3);
    }

    #[test]
    fn middle_branch_selects_one_or_three() {
        let t = thresholds([10.0, 1.0, 0.0, 0.0, 20.0, 1.0]);
        assert_eq!(action_state(&input(15.0, 0.0, 0.0), &t, 30.0), 1);
        assert_eq!(action_state(&input(15.0, 5.0, 0.0), &t, 30.0), 3);
    }

    #[test]
    fn far_branch_uses_speed_limit_and_returns_zero() {
        let t = thresholds([10.0, 1.0, 0.0, 0.0, 20.0, 1.0]);
        assert_eq!(action_state(&input(25.0, 2.0, 0.0), &t, 30.0), 3);
        assert_eq!(action_state(&input(40.0, 2.0, 0.0), &t, 30.0), 0);
    }
}
