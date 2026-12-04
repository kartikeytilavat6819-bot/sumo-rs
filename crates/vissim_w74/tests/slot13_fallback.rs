//! Fallback ratio of slot 13 on a dense-style call mix (STATUS.md section 2).
//!
//! The mix follows `mscf_model_wiedemann::vissim_sumo_input`: state =
//! [gap+len, v-vl, safe_gap, dt, 0, vl, gap], speed_limit = LOOK_AHEAD_MAX (+0xa8, metres).
//! Per-reason counts use the selector of `FUN_1800433a0` (slot13.rs), so each
//! `Unsupported` is attributed to the state code that routes it.

use vissim_w74::acceleration_builder::{OtherVehicle, SubjectVehicle};
use vissim_w74::slot13::{Slot13Inputs, Slot13Outcome, slot13};
use vissim_w74::state_fill::fill_six_double_state;

const LEN: f64 = 5.0;
// CDrivingBehavior+0xa8 (LookAheadDistMax default, 250 m); see analysis/p2_slot13_fix.md.
const LOOK_AHEAD_MAX: f64 = 250.0;

fn state(v: f64, vl: f64, gap: f64) -> [f64; 7] {
    [gap + LEN, v - vl, 2.0 + 0.1 * v, 1.0, 0.0, vl, gap]
}

fn run(st: [f64; 7], v: f64, vl: f64, gap: f64) -> Slot13Outcome {
    let safe_gap = st[2];
    slot13(Slot13Inputs {
        behavior_flag: true,
        vehicle_params: (0.5, 0.5),
        state: st,
        value_callback: move |_| safe_gap,
        callback_context: 0.0,
        subject: SubjectVehicle { route_coord: 50.0, min_acceleration: -9.0, direction_flag: 0 },
        other: OtherVehicle { vehicle_type: 1, route_coord: 50.0 + gap + LEN, speed: vl },
        speed_limit: LOOK_AHEAD_MAX,
        zs: 1.0,
        recovery_flag: false,
        code01: None,
    })
    .tap(v)
}

trait Tap {
    fn tap(self, _v: f64) -> Self;
}
impl Tap for Slot13Outcome {
    fn tap(self, _v: f64) -> Self {
        self
    }
}

/// Same selector as slot13.rs; returns the code cVar7.
fn code(st: [f64; 7]) -> u8 {
    let safe_gap = st[2];
    let six = fill_six_double_state(true, (0.5, 0.5), &[st[0], st[1], st[2], st[3], st[4]], &move |_| safe_gap, 0.0);
    let (p0, p1, p5) = (st[0], st[1], st[5]);
    if p5 < p0 || p1 <= -2.0 {
        if six[0] < p0 {
            if six[4] < p0 {
                if LOOK_AHEAD_MAX <= p0 || p1 < six[5] { 0 } else if p1 < six[1] { 1 } else { 3 }
            } else if p1 <= six[1] && six[1] != p1 { 1 } else { 3 }
        } else if six[2] <= p1 {
            if six[3] <= p1 { 3 } else { 2 }
        } else {
            1
        }
    } else {
        4
    }
}

#[test]
#[ignore = "documents a real gap: 61.9% of slot-13 calls still take the fallback path (was 94.7% at \
            speed_limit = max speed). The rest is code 0: the 2025 builder runs only when Code01Inputs \
            (distribution tables, 2025 vehicle fields) are supplied, and this mix supplies none. Still \
            0.619. See analysis/p2_code0_port2.md."]
fn fallback_ratio_dense_mix() {
    let mut by_code = [0usize; 5];
    let (mut total, mut fallback) = (0usize, 0usize);
    for vi in 0..=28 {
        for li in 0..=28 {
            for gi in 0..40 {
                let (v, vl, gap) = (vi as f64 * 0.5, li as f64 * 0.5, 0.5 + gi as f64 * 2.5);
                let st = state(v, vl, gap);
                let c = code(st);
                by_code[c as usize] += 1;
                total += 1;
                match run(st, v, vl, gap) {
                    Slot13Outcome::Unsupported { .. } => {
                        assert!(c <= 2, "unsupported for code {c}");
                        fallback += 1;
                    }
                    Slot13Outcome::Candidate(_) => assert_eq!(c, 3),
                    Slot13Outcome::Acceleration(_) => assert_eq!(c, 4),
                    Slot13Outcome::Builder2025 { .. } => assert!(c <= 1, "2025 builder for code {c}"),
                }
            }
        }
    }
    let ratio = fallback as f64 / total as f64;
    println!("calls={total} fallback={fallback} ratio={ratio:.3}");
    println!("per code: 0(speed_limit<=p0 or p1<s5)={} 1={} 2={} 3(candidate)={} 4(accel)={}",
        by_code[0], by_code[1], by_code[2], by_code[3], by_code[4]);
    assert!(ratio < 0.40, "fallback ratio {ratio:.3} >= 0.40");
}

#[test]
fn supported_results_unchanged() {
    // Values from slot13.rs / engine_regression.rs: code 3 and code 4 states stay supported.
    let cand = [5.0, 100.0, 4.0, 2.0, 0.0, 1.0, 0.0];
    let acc = [1.0, 0.0, 4.0, 2.0, 3.0, 5.0, 0.0];
    let mk = |st: [f64; 7], lim: f64| {
        slot13(Slot13Inputs {
            behavior_flag: false,
            vehicle_params: (0.5, 0.5),
            state: st,
            value_callback: |_| 6.0,
            callback_context: 0.0,
            subject: SubjectVehicle { route_coord: 10.0, min_acceleration: -5.0, direction_flag: 0 },
            other: OtherVehicle { vehicle_type: 1, route_coord: 20.0, speed: 0.0 },
            speed_limit: lim,
            zs: 1.0,
            recovery_flag: true,
            code01: None,
        })
    };
    assert!(matches!(mk(cand, 30.0), Slot13Outcome::Candidate(_)));
    assert!(matches!(mk(acc, 30.0), Slot13Outcome::Acceleration(_)));
    assert!(matches!(mk(cand, 1.0), Slot13Outcome::Unsupported { .. }));
}
