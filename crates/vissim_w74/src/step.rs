//! Compose the translated W74 pieces into one acceleration step.

use crate::acceleration_builder::{OtherVehicle, SubjectVehicle};
use crate::comfort_gap_2025::Code01Inputs;
use crate::slot13::{Slot13Inputs, Slot13Outcome, slot13};

/// Source of the acceleration produced by [`step`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepSource {
    Candidate,
    Acceleration,
    Builder2025,
    Fallback,
}

/// Output of [`step`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepOutput {
    pub acceleration: f64,
    pub state_code: u8,
    pub source: StepSource,
}

/// Inputs for [`step`], containing everything [`Slot13Inputs`] needs plus the
/// clamp bounds.
pub struct StepInputs<F> {
    pub behavior_flag: bool,
    pub vehicle_params: (f64, f64),
    pub state: [f64; 7],
    pub value_callback: F,
    pub callback_context: f64,
    pub subject: SubjectVehicle,
    pub other: OtherVehicle,
    pub speed_limit: f64,
    pub zs: f64,
    pub recovery_flag: bool,
    pub emergency_decel: f64,
    pub max_accel: f64,
    /// 2025 code-0/1 inputs; `None` leaves codes 0/1 on the fallback.
    pub code01: Option<Code01Inputs>,
}

/// Run one W74 acceleration step.
pub fn step<F, G>(inputs: StepInputs<F>, fallback: G) -> StepOutput
where
    F: Fn(f64) -> f64,
    G: FnOnce() -> f64,
{
    let emergency_decel = inputs.emergency_decel;
    let max_accel = inputs.max_accel;

    let slot_inputs = Slot13Inputs {
        behavior_flag: inputs.behavior_flag,
        vehicle_params: inputs.vehicle_params,
        state: inputs.state,
        value_callback: inputs.value_callback,
        callback_context: inputs.callback_context,
        subject: inputs.subject,
        other: inputs.other,
        speed_limit: inputs.speed_limit,
        zs: inputs.zs,
        recovery_flag: inputs.recovery_flag,
        code01: inputs.code01,
    };

    let (mut acceleration, state_code, source) = match slot13(slot_inputs) {
        Slot13Outcome::Candidate(result) => (result.d_accel, 3u8, StepSource::Candidate),
        Slot13Outcome::Acceleration(result) => (result.acceleration, 4u8, StepSource::Acceleration),
        Slot13Outcome::Builder2025 { code, acceleration } => (acceleration, code, StepSource::Builder2025),
        Slot13Outcome::Unsupported { .. } => (fallback(), 0u8, StepSource::Fallback),
    };

    acceleration = acceleration.clamp(-emergency_decel, max_accel);

    StepOutput {
        acceleration,
        state_code,
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slot13::{Slot13Inputs, Slot13Outcome, slot13};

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

    fn make_step_inputs(
        state: [f64; 7],
        speed_limit: f64,
        emergency_decel: f64,
        max_accel: f64,
    ) -> StepInputs<impl Fn(f64) -> f64> {
        StepInputs {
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
            emergency_decel,
            max_accel,
            code01: None,
        }
    }

    fn make_slot_inputs(state: [f64; 7], speed_limit: f64) -> Slot13Inputs<impl Fn(f64) -> f64> {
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
    fn code3_returns_d_accel_and_candidate_source() {
        let state = [5.0, 100.0, 4.0, 2.0, 0.0, 1.0, 0.0];
        let slot = make_slot_inputs(state, 30.0);
        let expected = match slot13(slot) {
            Slot13Outcome::Candidate(r) => r.d_accel,
            _ => panic!("expected candidate"),
        };
        let inputs = make_step_inputs(state, 30.0, 10.0, 10.0);
        let out = step(inputs, || 0.0);
        assert_eq!(out.state_code, 3);
        assert_eq!(out.source, StepSource::Candidate);
        assert!((out.acceleration - expected).abs() < 1e-12);
    }

    #[test]
    fn code4_returns_acceleration_and_acceleration_source() {
        let state = [1.0, 0.0, 4.0, 2.0, 3.0, 5.0, 0.0];
        let slot = make_slot_inputs(state, 30.0);
        let expected = match slot13(slot) {
            Slot13Outcome::Acceleration(r) => r.acceleration,
            _ => panic!("expected acceleration"),
        };
        let inputs = make_step_inputs(state, 30.0, 10.0, 10.0);
        let out = step(inputs, || 0.0);
        assert_eq!(out.state_code, 4);
        assert_eq!(out.source, StepSource::Acceleration);
        assert!((out.acceleration - expected).abs() < 1e-12);
    }

    #[test]
    fn unsupported_calls_fallback_exactly_once() {
        use std::cell::Cell;
        let state = [5.0, 100.0, 4.0, 2.0, 0.0, 1.0, 0.0];
        let inputs = make_step_inputs(state, 1.0, 10.0, 10.0);
        let count = Cell::new(0usize);
        let out = step(inputs, || {
            count.set(count.get() + 1);
            7.0
        });
        assert_eq!(count.get(), 1);
        assert_eq!(out.state_code, 0);
        assert_eq!(out.source, StepSource::Fallback);
        assert!((out.acceleration - 7.0).abs() < 1e-12);
    }

    #[test]
    fn clamp_works() {
        let state = [5.0, 100.0, 4.0, 2.0, 0.0, 1.0, 0.0];
        let inputs = make_step_inputs(state, 1.0, 2.0, 5.0);
        let out = step(inputs, || 100.0);
        assert!((out.acceleration - 5.0).abs() < 1e-12);

        let state = [5.0, 100.0, 4.0, 2.0, 0.0, 1.0, 0.0];
        let inputs = make_step_inputs(state, 1.0, 2.0, 5.0);
        let out = step(inputs, || -100.0);
        assert!((out.acceleration + 2.0).abs() < 1e-12);
    }
}
