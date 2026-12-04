//! Port of VISSIM 2027 Simulation.dll W74 vtable slot 13 (0x1800433a0).
//!
//! Outer step dispatcher: computes the six-double state via
//! `fill_six_double_state`, selects a state code `cVar7` in {0..4}, and
//! dispatches to either the acceleration-candidate builder (code 3), the
//! slot-14 acceleration builder (code 4), the 2025 builder (codes 0, 1, when
//! `Code01Inputs` are supplied), or an unported cached-speed path (code 2).

use crate::acceleration_builder::{OtherVehicle, Slot14Result, SubjectVehicle, build_acceleration};
use crate::acceleration_candidates::{
    AccelerationCandidateInputs, AccelerationCandidateResult, acceleration_candidates,
};
use crate::comfort_gap_2025::{Code01Inputs, build_2025};
use crate::state_fill::fill_six_double_state;

/// Typed inputs for the slot-13 dispatcher.
pub struct Slot13Inputs<F> {
    /// Behavior flag at `CDrivingBehavior + 0x250`.
    pub behavior_flag: bool,
    /// Vehicle-class parameters `(first, second)` used by the state filler.
    pub vehicle_params: (f64, f64),
    /// Seven-double state array: indices 0..5 feed `fill_six_double_state`,
    /// index 5 is `param_4[5]` and index 6 is `param_4[6]`.
    pub state: [f64; 7],
    /// Vtable callback used by `fill_six_double_state`.
    pub value_callback: F,
    /// Context passed to `value_callback`.
    pub callback_context: f64,
    pub subject: SubjectVehicle,
    pub other: OtherVehicle,
    /// Double at `CDrivingBehavior + 0xa8` used by the state-code selection.
    pub speed_limit: f64,
    /// Global `ZS` passed to the slot-14 builder.
    pub zs: f64,
    /// Recovery/permission flag passed to the slot-14 builder.
    pub recovery_flag: bool,
    /// 2025 builder inputs for codes 0 and 1. `None` when the caller has no
    /// distribution tables or 2025 vehicle fields: those codes then stay Unsupported.
    pub code01: Option<Code01Inputs>,
}

/// Outcome of the slot-13 dispatcher.
#[derive(Debug)]
pub enum Slot13Outcome {
    /// Codes 0, 1 (missing inputs) and 2: path not ported or inputs not supplied.
    Unsupported { reason: &'static str },
    /// Code 3: result of the acceleration-candidate builder.
    Candidate(AccelerationCandidateResult),
    /// Code 4: result of the slot-14 acceleration builder.
    Acceleration(Slot14Result),
    /// Codes 0 and 1: trailing of the 2025 builder, used as the acceleration.
    Builder2025 { code: u8, acceleration: f64 },
}

/// Translate `FUN_1800433a0`.
pub fn slot13<F>(inputs: Slot13Inputs<F>) -> Slot13Outcome
where
    F: Fn(f64) -> f64,
{
    let mut state5 = [0.0; 5];
    state5.copy_from_slice(&inputs.state[..5]);

    let six = fill_six_double_state(
        inputs.behavior_flag,
        inputs.vehicle_params,
        &state5,
        &inputs.value_callback,
        inputs.callback_context,
    );

    let s0 = six[0]; // local_1a8
    let s1 = six[1]; // local_1a0
    let s2 = six[2]; // local_198
    let s3 = six[3]; // local_190
    let s4 = six[4]; // local_188
    let s5 = six[5]; // local_180

    let p0 = inputs.state[0]; // *param_4
    let p1 = inputs.state[1]; // param_4[1]
    let p5 = inputs.state[5]; // param_4[5]
    let speed_limit = inputs.speed_limit; // *(behavior+0xa8)

    let c_var7: u8 = if p5 < p0 || p1 <= -2.0 {
        if s0 < p0 {
            if s4 < p0 {
                if speed_limit <= p0 || p1 < s5 {
                    0
                } else {
                    let mut c = 3u8;
                    if p1 < s1 {
                        c = 1;
                    }
                    c
                }
            } else {
                let mut c = 3u8;
                if p1 <= s1 && s1 != p1 {
                    c = 1;
                }
                c
            }
        } else if s2 <= p1 {
            if s3 <= p1 { 3 } else { 2 }
        } else {
            1
        }
    } else {
        4
    };

    match c_var7 {
        3 => {
            let candidate_inputs = AccelerationCandidateInputs {
                state: six,
                subject_speed: inputs.subject.route_coord,
                subject_min_accel: inputs.subject.min_acceleration,
                direction_flag: inputs.subject.direction_flag,
                other_speed: inputs.other.route_coord,
                other_e0: inputs.other.speed,
                other_type_byte: inputs.other.vehicle_type as u8,
                callback_result: (inputs.value_callback)(inputs.callback_context),
            };
            Slot13Outcome::Candidate(acceleration_candidates(&candidate_inputs))
        }
        4 => {
            let acceleration = build_acceleration(
                inputs.subject,
                inputs.other,
                &six,
                inputs.zs,
                inputs.recovery_flag,
            );
            Slot13Outcome::Acceleration(acceleration)
        }
        0 | 1 => match inputs.code01.as_ref() {
            None => Slot13Outcome::Unsupported {
                reason: "2025 code-0/1 inputs (distribution tables, vehicle fields) not supplied",
            },
            Some(c) => match build_2025(c) {
                Some(acceleration) => Slot13Outcome::Builder2025 { code: c_var7, acceleration },
                None => Slot13Outcome::Unsupported {
                    reason: "2025 code-0/1 keyed map tree not ported",
                },
            },
        },
        _ => Slot13Outcome::Unsupported {
            reason: "code-2 cached-speed path not ported",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subject() -> SubjectVehicle {
        SubjectVehicle {
            route_coord: 10.0,
            min_acceleration: -5.0,
            direction_flag: 0,
        }
    }

    fn other() -> OtherVehicle {
        OtherVehicle {
            vehicle_type: 1,
            route_coord: 20.0,
            speed: 0.0,
        }
    }

    fn inputs(state: [f64; 7], speed_limit: f64) -> Slot13Inputs<impl Fn(f64) -> f64> {
        Slot13Inputs {
            behavior_flag: false,
            vehicle_params: (0.5, 0.5),
            state,
            value_callback: |_| 6.0,
            callback_context: 0.0,
            subject: subject(),
            other: other(),
            speed_limit,
            zs: 1.0,
            recovery_flag: true,
            code01: None,
        }
    }

    #[test]
    fn forces_state_code_3() {
        // p5(1) < p0(5); six[0]=six[4]=0 < p0; speed_limit(30) > p0;
        // p1(100) >= six[5], so the first branch yields cVar7 == 3.
        let state = [5.0, 100.0, 4.0, 2.0, 0.0, 1.0, 0.0];
        let out = slot13(inputs(state, 30.0));
        assert!(matches!(out, Slot13Outcome::Candidate(_)));
    }

    #[test]
    fn forces_state_code_4() {
        // p5(5) >= p0(1) and p1(0) > -2.0, so the outer condition is false
        // and cVar7 == 4.
        let state = [1.0, 0.0, 4.0, 2.0, 3.0, 5.0, 0.0];
        let out = slot13(inputs(state, 30.0));
        assert!(matches!(out, Slot13Outcome::Acceleration(_)));
    }

    #[test]
    fn forces_unsupported_code() {
        // speed_limit(1) <= p0(5) makes the first branch yield cVar7 == 0.
        let state = [5.0, 100.0, 4.0, 2.0, 0.0, 1.0, 0.0];
        let out = slot13(inputs(state, 1.0));
        match out {
            Slot13Outcome::Unsupported { reason } => {
                assert_eq!(reason, "2025 code-0/1 inputs (distribution tables, vehicle fields) not supplied");
            }
            _ => panic!("expected unsupported outcome"),
        }
    }
}
