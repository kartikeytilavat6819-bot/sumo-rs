//! Single typed decision API over the translated W74 pieces.
//!
//! Composes, without adding behaviour:
//! - longitudinal step: [`crate::step::step`] (slot 13 + clamp),
//! - lane change: [`crate::lane_change::wunsch_spw_richtung`] and
//!   [`crate::lane_change::rear_adjacent_reaches_front_earlier`],
//! - priority/conflict: [`crate::priority_real::handle_priority_tree`],
//! - signal state: [`crate::signal_real::update_signal_groups`].
//!
//! Unported network objects are reached only through [`Network`].

use crate::lane_change::{
    RearReachInput, WunschInput, WunschOutput, rear_adjacent_reaches_front_earlier,
    wunsch_spw_richtung,
};
use crate::priority_real::{ConflictMarker, GapEval, PriorityRuleInput, handle_priority_tree};
use crate::signal_real::{SignalGroupSim, State, update_signal_groups};
use crate::step::{StepInputs, StepOutput, step};

/// Callbacks into network objects whose code is not ported.
pub trait Network {
    /// Slot-13 codes 0, 1, 2 (network/comfort-gap/cached-speed path).
    fn longitudinal_fallback(&mut self) -> f64;
    /// `FUN_180173050`: per-item gap evaluation of a conflict marker.
    fn evaluate_gap(&mut self, marker: &ConflictMarker, context: u64, key: u64) -> GapEval;
}

/// One decision to take.
pub enum Request<'a, F> {
    Longitudinal(StepInputs<F>),
    LaneChange(&'a WunschInput<'a>),
    RearReach(&'a RearReachInput),
    Priority {
        rule: PriorityRuleInput,
        markers: &'a mut [ConflictMarker],
    },
    Signal {
        flag: bool,
        default: &'a mut SignalGroupSim,
        calling: &'a mut SignalGroupSim,
        sim_time: f64,
    },
}

/// Result of [`decide`], one variant per [`Request`] variant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Decision {
    Longitudinal(StepOutput),
    LaneChange(WunschOutput),
    RearReach(bool),
    /// `true` when any marker item was blocked (C++ then calls `FUN_18016f2c0`).
    Priority(bool),
    /// `next` states written to the default and calling groups.
    Signal {
        default_next: State,
        calling_next: State,
    },
}

/// Dispatch one request to the translated module that owns it.
pub fn decide<F, N>(request: Request<'_, F>, network: &mut N) -> Decision
where
    F: Fn(f64) -> f64,
    N: Network + ?Sized,
{
    match request {
        Request::Longitudinal(inputs) => {
            let (state, emergency_decel) = (inputs.state, inputs.emergency_decel);
            let mut out = step(inputs, || network.longitudinal_fallback());
            out.acceleration = gap_guard(out.acceleration, &state, emergency_decel);
            Decision::Longitudinal(out)
        }
        Request::LaneChange(input) => Decision::LaneChange(wunsch_spw_richtung(input)),
        Request::RearReach(input) => {
            Decision::RearReach(rear_adjacent_reaches_front_earlier(input))
        }
        Request::Priority { rule, markers } => {
            Decision::Priority(handle_priority_tree(&rule, markers, |m, ctx, key| {
                network.evaluate_gap(m, ctx, key)
            }))
        }
        Request::Signal {
            flag,
            default,
            calling,
            sim_time,
        } => {
            update_signal_groups(flag, default, calling, sim_time);
            Decision::Signal {
                default_next: default.next,
                calling_next: calling.next,
            }
        }
    }
}

/// Cap the acceleration so the one-step (Euler) predicted net gap stays >= 0,
/// assuming the leader keeps its speed. Uses the SUMO state mapping
/// (`mscf_model_wiedemann::vissim_sumo_input`): `state[1]` = v - v_leader,
/// `state[3]` = dt, `state[6]` = net gap. A gap <= 0 means "not supplied" and
/// leaves the acceleration unchanged; slot 13 never reads `state[6]`.
/// Fixes the FullModel collisions on lane 19_0 (calibration 2: gap -0.5 m).
fn gap_guard(acceleration: f64, state: &[f64; 7], emergency_decel: f64) -> f64 {
    let (dv, dt, gap) = (state[1], state[3], state[6]);
    if dt <= 0.0 || gap <= 0.0 {
        return acceleration;
    }
    // gap - (v + a*dt - v_leader)*dt >= 0  <=>  a <= (gap/dt - dv)/dt
    let bound = (gap / dt - dv) / dt;
    acceleration.min(bound).max(-emergency_decel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acceleration_builder::{OtherVehicle, SubjectVehicle};
    use crate::lane_change::{LaneFlags, LaneInfo, LinkLanes};
    use crate::priority_real::MarkerItem;
    use crate::signal_real::Timings;
    use crate::step::StepSource;

    #[derive(Default)]
    struct Net {
        fallback_calls: usize,
        gap_calls: usize,
        gap: f64,
    }

    impl Network for Net {
        fn longitudinal_fallback(&mut self) -> f64 {
            self.fallback_calls += 1;
            7.0
        }
        fn evaluate_gap(&mut self, _: &ConflictMarker, _: u64, key: u64) -> GapEval {
            self.gap_calls += 1;
            GapEval {
                gap_a: self.gap,
                gap_b: self.gap,
                item_value: key + 100,
                writes: vec![(0, 42)],
            }
        }
    }

    type NoStep = fn(f64) -> f64;

    fn step_inputs(state: [f64; 7], speed_limit: f64) -> StepInputs<NoStep> {
        StepInputs {
            behavior_flag: false,
            vehicle_params: (0.5, 0.5),
            state,
            value_callback: |_| 6.0,
            callback_context: 0.0,
            subject: SubjectVehicle {
                route_coord: 10.0,
                min_acceleration: -5.0,
                direction_flag: 0,
            },
            other: OtherVehicle {
                vehicle_type: 1,
                route_coord: 20.0,
                speed: 0.0,
            },
            speed_limit,
            zs: 1.0,
            recovery_flag: true,
            emergency_decel: 10.0,
            max_accel: 10.0,
            code01: None,
        }
    }

    #[test]
    fn longitudinal_matches_step_and_uses_network_fallback() {
        let state = [5.0, 100.0, 4.0, 2.0, 0.0, 1.0, 0.0];
        let mut net = Net::default();
        // Same state as step.rs's code-3 test.
        let direct = step(step_inputs(state, 30.0), || 0.0);
        let got = decide(Request::Longitudinal(step_inputs(state, 30.0)), &mut net);
        assert_eq!(got, Decision::Longitudinal(direct));
        assert_eq!(net.fallback_calls, 0);

        // speed_limit 1.0 selects the unported path (step.rs fallback test).
        match decide(Request::Longitudinal(step_inputs(state, 1.0)), &mut net) {
            Decision::Longitudinal(o) => {
                assert_eq!(o.source, StepSource::Fallback);
                assert_eq!(o.acceleration, 7.0);
            }
            d => panic!("unexpected {d:?}"),
        }
        assert_eq!(net.fallback_calls, 1);
    }

    #[test]
    fn gap_guard_caps_acceleration_to_keep_gap() {
        // Closing at 2 m/s, dt 0.1 s, 0.1 m net gap: bound (1 - 2)/0.1 = -10.
        let s = [0.0, 2.0, 0.0, 0.1, 0.0, 0.0, 0.1];
        let a = gap_guard(3.0, &s, 9.0);
        assert_eq!(a, -9.0); // limited by emergency decel
        let a = gap_guard(3.0, &s, 20.0);
        assert!((a - -10.0).abs() < 1e-9);
        // Predicted gap after the step is exactly 0, not negative.
        let (v_leader, v) = (5.0, 7.0);
        let v_new = v + a * 0.1;
        assert!((0.1 - (v_new - v_leader) * 0.1).abs() < 1e-12);
        // Large gap: not binding.
        let far = [0.0, 2.0, 0.0, 0.1, 0.0, 0.0, 100.0];
        assert_eq!(gap_guard(1.5, &far, 9.0), 1.5);
        // No gap supplied (<= 0) or no dt: unchanged.
        assert_eq!(
            gap_guard(1.5, &[0.0, 2.0, 0.0, 0.1, 0.0, 0.0, 0.0], 9.0),
            1.5
        );
        assert_eq!(
            gap_guard(1.5, &[0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.1], 9.0),
            1.5
        );
    }

    #[test]
    fn longitudinal_decide_applies_gap_guard() {
        // Same state as the step.rs code-3 test, plus a 0.5 m gap in state[6]
        // (slot 13 ignores it): bound (0.25 - 100)/2 is below -emergency_decel.
        let state = [5.0, 100.0, 4.0, 2.0, 0.0, 1.0, 0.5];
        let direct = step(step_inputs(state, 30.0), || 0.0);
        let mut net = Net::default();
        match decide(Request::Longitudinal(step_inputs(state, 30.0)), &mut net) {
            Decision::Longitudinal(o) => {
                assert_eq!(o.acceleration, -10.0);
                assert_eq!((o.source, o.state_code), (direct.source, direct.state_code));
            }
            d => panic!("unexpected {d:?}"),
        }
    }

    #[test]
    fn lane_change_and_rear_reach_dispatch() {
        let free = LaneFlags::default();
        let lanes = [free; 3];
        let info = LaneInfo::default();
        let input = WunschInput {
            lane: 1,
            lanes: LinkLanes(&lanes),
            ongoing_lc_target: Some(3),
            pos: 0.0,
            on_route: false,
            dwelling: false,
            cur: info,
            left: info,
            right: info,
            reserve: 0.0,
            want_left_flag: false,
            want_right_flag: false,
        };
        let mut net = Net::default();
        let got = decide::<NoStep, _>(Request::LaneChange(&input), &mut net);
        assert_eq!(got, Decision::LaneChange(wunsch_spw_richtung(&input)));
        assert!(matches!(got, Decision::LaneChange(o) if o.dir == 1));

        let rear = RearReachInput {
            own_speed: 10.0,
            reachable_speed: 10.0,
            front_speed: 5.0,
            rear_speed: 8.0,
            accel: 1.0,
            dist_a: 0.0,
            dist_b: 0.0,
            gross_distance: 10.0,
        };
        // |front| <= |rear| is the early `false` exit.
        assert_eq!(
            decide::<NoStep, _>(Request::RearReach(&rear), &mut net),
            Decision::RearReach(false)
        );
    }

    fn markers() -> Vec<ConflictMarker> {
        vec![ConflictMarker {
            threshold_f0: 2.0,
            threshold_f8: 2.0,
            context: 9,
            items: vec![MarkerItem {
                key: 1,
                value_08: 0,
                value_10: 0,
            }],
        }]
    }

    #[test]
    fn priority_dispatch_routes_gap_eval_through_network() {
        let rule = PriorityRuleInput {
            use_sc_condition: false,
            sc_condition: 0,
            sc_state: 0,
        };
        let mut net = Net {
            gap: 1.0,
            ..Net::default()
        };
        let mut m = markers();
        let got = decide::<NoStep, _>(
            Request::Priority {
                rule,
                markers: &mut m,
            },
            &mut net,
        );
        assert_eq!(got, Decision::Priority(true));
        assert_eq!(net.gap_calls, 1);
        assert_eq!(m[0].items[0].value_08, 101);
        assert_eq!(m[0].items[0].value_10, 42);

        // SC gate closed: early return, network never called.
        let gated = PriorityRuleInput {
            use_sc_condition: true,
            sc_condition: 0,
            sc_state: 2,
        };
        let mut m = markers();
        let got = decide::<NoStep, _>(
            Request::Priority {
                rule: gated,
                markers: &mut m,
            },
            &mut net,
        );
        assert_eq!(got, Decision::Priority(false));
        assert_eq!(net.gap_calls, 1);
    }

    #[test]
    fn signal_dispatch_matches_update_signal_groups() {
        let t = Timings {
            t38: 5.0,
            t48: 2.0,
            t50: 3.0,
            t58: 4.0,
            t78: 1.0,
        };
        let (mut d1, mut c1) = (SignalGroupSim::new(2, t), SignalGroupSim::new(1, t));
        let (mut d2, mut c2) = (d1, c1);
        update_signal_groups(true, &mut d2, &mut c2, 10.0);
        let got = decide::<NoStep, _>(
            Request::Signal {
                flag: true,
                default: &mut d1,
                calling: &mut c1,
                sim_time: 10.0,
            },
            &mut Net::default(),
        );
        assert_eq!(
            got,
            Decision::Signal {
                default_next: d2.next,
                calling_next: c2.next
            }
        );
        assert_eq!((d1, c1), (d2, c2));
    }
}
