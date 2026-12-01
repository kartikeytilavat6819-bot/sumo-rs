//! Stable longitudinal W74 controller built from the published desired-distance
//! formula. Used as the safety fallback when the full decompiled step needs an
//! unportable VISSIM state value.

use crate::desired_distance::desired_distance;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ControllerParams {
    pub ax: f64,
    pub bx_add: f64,
    pub bx_mult: f64,
    pub z: f64,
    pub max_accel: f64,
    pub max_decel: f64,
    pub min_gap: f64,
}

/// Compute longitudinal acceleration for a follower.
///
/// `gap` is the net bumper-to-bumper gap. The controller brakes when the gap is
/// below the W74 desired distance and otherwise accelerates toward the desired
/// speed with a closing-speed correction.
pub fn acceleration(
    p: &ControllerParams,
    speed: f64,
    desired_speed: f64,
    gap: f64,
    leader_speed: f64,
    dt: f64,
) -> f64 {
    if gap <= p.min_gap {
        return -p.max_decel;
    }

    let target_gap = desired_distance(p.ax, p.bx_add, p.bx_mult, p.z, speed);
    if gap < target_gap {
        let deficit = ((target_gap - gap) / target_gap).clamp(0.0, 1.0);
        let closing = ((speed - leader_speed).max(0.0)) / dt.max(0.1);
        return -(p.max_decel * deficit + 0.5 * closing).clamp(0.0, p.max_decel);
    }

    let free = p.max_accel * (1.0 - (speed / desired_speed.max(0.1)).powi(2));
    let closing = if speed > leader_speed {
        -((speed - leader_speed).powi(2)) / (2.0 * (gap - target_gap).max(0.1))
    } else {
        0.0
    };
    (free + closing).clamp(-p.max_decel, p.max_accel)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> ControllerParams {
        ControllerParams {
            ax: 2.0,
            bx_add: 2.0,
            bx_mult: 3.0,
            z: 0.5,
            max_accel: 3.0,
            max_decel: 6.0,
            min_gap: 0.5,
        }
    }

    #[test]
    fn stops_at_minimum_gap() {
        let p = params();
        assert_eq!(acceleration(&p, 10.0, 15.0, 0.2, 0.0, 0.1), -6.0);
    }

    #[test]
    fn brakes_below_desired_distance() {
        let p = params();
        let a = acceleration(&p, 10.0, 15.0, 5.0, 10.0, 0.1);
        assert!(a < 0.0 && a >= -6.0);
    }

    #[test]
    fn accelerates_in_free_flow() {
        let p = params();
        assert!(acceleration(&p, 5.0, 15.0, 100.0, 0.0, 0.1) > 0.0);
    }

    #[test]
    fn never_exceeds_limits() {
        let p = params();
        let a = acceleration(&p, 0.0, 15.0, 100.0, 0.0, 0.1);
        assert!(a <= p.max_accel && a >= -p.max_decel);
    }
}
