//! Integration tests for the RBC (ring-barrier controller) path over the public API:
//! phase configs -> `RbcRuntime` / `SignalEngine::rbc` -> interval / display / state codes.
//!
//! All phase timings are in tenths of a second. With `dt` per step, a phase that turns green
//! at step `s` has `elapsed = (n - s) * dt` at step `n`, so transitions below are exact.

use std::collections::BTreeMap;

use vissim_w74::rbc_controller::{
    RbcError, RbcSignalGroup, set_signal_group_state, to_vissim_state,
};
use vissim_w74::rbc_runtime::{
    Interval, MAX_RINGS, PhaseConfig, RbcRuntime, RuntimeError, SignalGroupOutput, StepInputs,
    color_to_vissim_state,
};
use vissim_w74::signal_engine::{EngineError, EngineInputs, SignalEngine, interval_display};
use vissim_w74::vap::SignalDisplay::{self, Amber, Green, Red};
use vissim_w74::vap_runtime::DetectorInput;

fn phase(sg_id: u32, ring: usize, barrier_group: u32, recall: bool) -> PhaseConfig {
    PhaseConfig {
        sg_id,
        ring,
        barrier_group,
        min_green: 50,
        passage: 20,
        max_green: 200,
        yellow: 30,
        red_clearance: 20,
        recall,
    }
}

/// Runs `steps` steps of `dt` tenths; `act(step)` lists the actuated groups (1-based steps).
fn run(
    rt: &mut RbcRuntime,
    steps: usize,
    dt: u32,
    act: impl Fn(usize) -> Vec<u32>,
) -> Vec<Vec<SignalGroupOutput>> {
    (1..=steps)
        .map(|s| {
            let a = act(s);
            rt.step(&StepInputs { dt, actuated: &a }).unwrap()
        })
        .collect()
}

fn iv(outs: &[Vec<SignalGroupOutput>], step: usize, sg: u32) -> Interval {
    outs[step - 1].iter().find(|o| o.sg_id == sg).unwrap().interval
}

fn at(time: f64) -> EngineInputs {
    EngineInputs {
        time,
        ..EngineInputs::default()
    }
}

fn detector(time: f64, port: u32, d: DetectorInput) -> EngineInputs {
    EngineInputs {
        time,
        detectors: [(port, d)].into_iter().collect(),
        ..EngineInputs::default()
    }
}

fn hit() -> DetectorInput {
    DetectorInput {
        front_ends: 1,
        ..DetectorInput::default()
    }
}

#[test]
fn single_ring_full_cycle_with_codes() {
    // 1 on recall, 2 called once at step 1 (calls persist until served).
    let mut rt = RbcRuntime::new(vec![phase(1, 0, 0, true), phase(2, 0, 0, false)]).unwrap();
    let outs = run(&mut rt, 21, 10, |s| if s == 1 { vec![2] } else { vec![] });

    let mut expect_1 = Vec::new();
    expect_1.extend(std::iter::repeat_n(Interval::Green, 5)); // steps 1..=5
    expect_1.extend(std::iter::repeat_n(Interval::Yellow, 3)); // 6..=8: min green 5 s gap-out
    expect_1.extend(std::iter::repeat_n(Interval::RedClearance, 2)); // 9..=10: yellow 3 s
    expect_1.extend(std::iter::repeat_n(Interval::Red, 10)); // 11..=20: red clearance 2 s
    expect_1.push(Interval::Green); // 21: recall brings 1 back once 2 has cleared
    let mut expect_2 = vec![Interval::Red; 10];
    expect_2.extend(std::iter::repeat_n(Interval::Green, 5)); // 11..=15
    expect_2.extend(std::iter::repeat_n(Interval::Yellow, 3)); // 16..=18: recall call on 1
    expect_2.extend(std::iter::repeat_n(Interval::RedClearance, 2)); // 19..=20
    expect_2.push(Interval::Red); // 21

    for s in 1..=21 {
        assert_eq!(iv(&outs, s, 1), expect_1[s - 1], "sg 1 step {s}");
        assert_eq!(iv(&outs, s, 2), expect_2[s - 1], "sg 2 step {s}");
    }

    // Color / VISSIM / RBC-internal codes follow the interval.
    for out in &outs {
        for o in out {
            let (color, vissim, rbc) = match o.interval {
                Interval::Green => (0, 2, 0),
                Interval::Yellow => (1, 1, 2),
                Interval::Red => (2, 8, 3),
                Interval::RedClearance => (3, 8, 3),
            };
            assert_eq!((o.color, o.vissim_state, o.rbc_state), (color, vissim, rbc));
        }
    }
    // Output order is configuration order; groups() mirrors the last write.
    assert_eq!(
        outs[20].iter().map(|o| o.sg_id).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(
        rt.groups(),
        &[
            RbcSignalGroup {
                id: 1,
                state: 0,
                flag: false
            },
            RbcSignalGroup {
                id: 2,
                state: 3,
                flag: false
            },
        ]
    );
    assert_eq!(rt.time(), 210);
}

#[test]
fn rests_in_green_without_conflicting_call() {
    let mut rt = RbcRuntime::new(vec![phase(1, 0, 0, true), phase(2, 0, 0, false)]).unwrap();
    // Far beyond max green: no other call, so 1 never leaves green.
    let outs = run(&mut rt, 40, 10, |_| vec![]);
    assert!(outs.iter().all(|o| o[0].interval == Interval::Green));
    assert!(outs.iter().all(|o| o[1].interval == Interval::Red));
    // A call on 2 at step 41: 1 is past min green and gap, so it goes yellow at once.
    let o = rt
        .step(&StepInputs {
            dt: 10,
            actuated: &[2],
        })
        .unwrap();
    assert_eq!((o[0].interval, o[1].interval), (Interval::Yellow, Interval::Red));
}

#[test]
fn no_calls_keep_everything_red() {
    let mut rt = RbcRuntime::new(vec![
        phase(2, 0, 0, false),
        phase(4, 0, 1, false),
        phase(6, 1, 0, false),
    ])
    .unwrap();
    let outs = run(&mut rt, 30, 10, |_| vec![]);
    for out in &outs {
        for o in out {
            assert_eq!((o.interval, o.vissim_state, o.rbc_state), (Interval::Red, 8, 3));
        }
    }
}

#[test]
fn passage_extension_then_gap_out() {
    // Detector on green phase 1 through step 8 keeps resetting the gap.
    let mut rt = RbcRuntime::new(vec![phase(1, 0, 0, true), phase(2, 0, 0, false)]).unwrap();
    let outs = run(&mut rt, 12, 10, |s| {
        let mut a = if s <= 8 { vec![1] } else { vec![] };
        if s == 1 {
            a.push(2);
        }
        a
    });
    // Gap reaches the 2 s passage at step 10 (last actuation at step 8).
    for s in 1..=9 {
        assert_eq!(iv(&outs, s, 1), Interval::Green, "step {s}");
    }
    assert_eq!(iv(&outs, 10, 1), Interval::Yellow);
    assert_eq!(iv(&outs, 12, 2), Interval::Red);
}

#[test]
fn constant_demand_maxes_out_with_half_second_steps() {
    let cfg = vec![
        PhaseConfig {
            max_green: 100,
            ..phase(1, 0, 0, true)
        },
        phase(2, 0, 0, false),
    ];
    let mut rt = RbcRuntime::new(cfg).unwrap();
    let outs = run(&mut rt, 40, 5, |_| vec![1, 2]);
    // Green from step 1, elapsed (n-1)*5 reaches max green 100 at step 21.
    assert_eq!(iv(&outs, 20, 1), Interval::Green);
    assert_eq!(iv(&outs, 21, 1), Interval::Yellow);
    // Yellow 30 -> RC at step 27, RC 20 -> red at step 31 when 2 starts.
    assert_eq!(iv(&outs, 26, 1), Interval::Yellow);
    assert_eq!(iv(&outs, 27, 1), Interval::RedClearance);
    assert_eq!(iv(&outs, 30, 1), Interval::RedClearance);
    assert_eq!((iv(&outs, 30, 2), iv(&outs, 31, 2)), (Interval::Red, Interval::Green));
    assert_eq!(iv(&outs, 31, 1), Interval::Red);
    assert_eq!(rt.time(), 200);
}

#[test]
fn rings_wait_for_each_other_at_the_barrier() {
    // Ring 0: 2 (barrier 0), 4 (barrier 1). Ring 1: 6 (barrier 0, long min green), 8 (barrier 1).
    let cfg = vec![
        phase(2, 0, 0, true),
        phase(4, 0, 1, false),
        PhaseConfig {
            min_green: 100,
            ..phase(6, 1, 0, true)
        },
        phase(8, 1, 1, false),
    ];
    let mut rt = RbcRuntime::new(cfg.clone()).unwrap();
    let outs = run(&mut rt, 26, 10, |s| if s == 1 { vec![4] } else { vec![] });

    assert_eq!((iv(&outs, 1, 2), iv(&outs, 1, 6)), (Interval::Green, Interval::Green));
    // Ring 0 gaps out at its own min green, ring 1 later.
    assert_eq!((iv(&outs, 6, 2), iv(&outs, 6, 6)), (Interval::Yellow, Interval::Green));
    assert_eq!(iv(&outs, 9, 2), Interval::RedClearance);
    assert_eq!((iv(&outs, 11, 2), iv(&outs, 11, 6)), (Interval::Red, Interval::Yellow));
    // Ring 0 idles: 4 cannot start before ring 1 reaches the barrier.
    for s in 11..=15 {
        assert_eq!(iv(&outs, s, 4), Interval::Red, "step {s}");
    }
    assert_eq!(iv(&outs, 14, 6), Interval::RedClearance);
    // Barrier crossed together: 4 green, 8 (never called) stays red.
    assert_eq!(
        (iv(&outs, 16, 4), iv(&outs, 16, 6), iv(&outs, 16, 8)),
        (Interval::Green, Interval::Red, Interval::Red)
    );
    // Recall calls on 2 / 6 end 4 after its min green; back across the barrier at step 26.
    assert_eq!(iv(&outs, 21, 4), Interval::Yellow);
    assert_eq!(iv(&outs, 24, 4), Interval::RedClearance);
    assert_eq!(
        (iv(&outs, 26, 2), iv(&outs, 26, 4), iv(&outs, 26, 6)),
        (Interval::Green, Interval::Red, Interval::Green)
    );

    // Same inputs, same outputs.
    let mut again = RbcRuntime::new(cfg).unwrap();
    assert_eq!(
        run(&mut again, 26, 10, |s| if s == 1 { vec![4] } else { vec![] }),
        outs
    );
}

#[test]
fn barrier_skips_groups_without_calls() {
    // Barrier groups 0, 5, 9; only 0 (recall) and 9 are ever called.
    let mut rt = RbcRuntime::new(vec![
        phase(1, 0, 0, true),
        phase(2, 0, 5, false),
        phase(3, 0, 9, false),
    ])
    .unwrap();
    let outs = run(&mut rt, 11, 10, |s| if s == 1 { vec![3] } else { vec![] });
    assert_eq!(iv(&outs, 6, 1), Interval::Yellow);
    assert_eq!(
        (iv(&outs, 11, 1), iv(&outs, 11, 2), iv(&outs, 11, 3)),
        (Interval::Red, Interval::Red, Interval::Green)
    );
}

#[test]
fn config_errors() {
    let mut cfg: Vec<PhaseConfig> = (0..MAX_RINGS)
        .map(|r| phase(r as u32 + 1, r, 0, false))
        .collect();
    assert!(RbcRuntime::new(cfg.clone()).is_ok());
    cfg.push(phase(9, MAX_RINGS, 0, false));
    assert_eq!(
        RbcRuntime::new(cfg).err(),
        Some(RuntimeError::RingOutOfRange {
            sg_id: 9,
            ring: MAX_RINGS
        })
    );
    assert_eq!(
        RbcRuntime::new(vec![phase(7, 0, 0, false), phase(7, 1, 1, false)]).err(),
        Some(RuntimeError::DuplicateSignalGroup(7))
    );

    // The engine wraps runtime errors.
    let e = SignalEngine::rbc(vec![phase(1, 4, 0, false)], BTreeMap::new()).err();
    assert_eq!(
        e,
        Some(EngineError::Rbc(RuntimeError::RingOutOfRange {
            sg_id: 1,
            ring: 4
        }))
    );
    assert_eq!(
        e.unwrap().to_string(),
        "RBC: RingOutOfRange { sg_id: 1, ring: 4 }"
    );

    // An empty controller steps without output.
    let mut empty = RbcRuntime::new(Vec::new()).unwrap();
    assert!(empty
        .step(&StepInputs {
            dt: 10,
            actuated: &[1]
        })
        .unwrap()
        .is_empty());
    assert_eq!(empty.time(), 10);
}

#[test]
fn signal_group_state_tables() {
    assert_eq!(color_to_vissim_state(0), 2);
    assert_eq!(color_to_vissim_state(1), 1);
    assert_eq!(color_to_vissim_state(2), 8);
    assert_eq!(color_to_vissim_state(3), 8);
    assert_eq!(color_to_vissim_state(7), 4);
    assert_eq!(interval_display(Interval::RedClearance), Red);

    let mut g = [RbcSignalGroup {
        id: 3,
        state: 0,
        flag: false,
    }];
    assert_eq!(
        set_signal_group_state(&mut g, 4, 2, false),
        Err(RbcError::UnknownSignalGroup(4))
    );
    // Flag is written before the range check, state is not.
    assert_eq!(
        set_signal_group_state(&mut g, 3, 14, true),
        Err(RbcError::InvalidVissimState(14))
    );
    assert_eq!((g[0].state, g[0].flag), (0, true));
    // State 0 returns before the flag write.
    set_signal_group_state(&mut g, 3, 0, false).unwrap();
    assert_eq!((g[0].state, g[0].flag), (5, true));

    assert_eq!(to_vissim_state(0), Ok(4));
    assert_eq!(to_vissim_state(3), Ok(1));
    assert_eq!(to_vissim_state(11), Err(RbcError::InvalidRbcState(11)));
    assert_eq!(to_vissim_state(-1), Err(RbcError::InvalidRbcState(-1)));
}

#[test]
fn engine_tenth_second_steps() {
    let cfg = vec![phase(1, 0, 0, true), phase(2, 0, 0, false)];
    let mut e = SignalEngine::rbc(cfg, BTreeMap::new()).unwrap();
    let mut shown: Vec<BTreeMap<u32, SignalDisplay>> = Vec::new();
    for k in 1..=110u32 {
        let mut inp = at(k as f64 / 10.0);
        if k == 1 {
            inp.calls.insert(2);
        }
        let out = e.step(&inp).unwrap();
        assert!((out.time - k as f64 / 10.0).abs() < 1e-9);
        shown.push(out.states);
    }
    let first = |sg: u32, d: SignalDisplay| shown.iter().position(|s| s[&sg] == d).unwrap() + 1;
    // Green from step 1; elapsed (k-1) tenths hits min green 50 at step 51.
    assert_eq!(first(1, Green), 1);
    assert_eq!(first(1, Amber), 51);
    assert_eq!(first(1, Red), 81); // red clearance shows red
    assert_eq!(first(2, Red), 1);
    assert_eq!(first(2, Green), 101);
}

#[test]
fn engine_detectors_and_time_errors() {
    let cfg = vec![phase(1, 0, 0, true), phase(2, 0, 0, false)];
    let groups: BTreeMap<u32, u32> = [(10, 1), (20, 2)].into_iter().collect();
    let mut e = SignalEngine::rbc(cfg, groups).unwrap();

    // Time must move forward on the tenth-second grid.
    for bad in [0.0, -1.0, 0.05] {
        match e.step(&at(bad)) {
            Err(EngineError::BadTime { expected, got }) => {
                assert_eq!(expected, "a tenth of a second after 0");
                assert_eq!(got, bad);
            }
            other => panic!("time {bad}: {other:?}"),
        }
    }

    // A zero detector reading does not call; an unmapped port is ignored.
    let o = e.step(&detector(1.0, 20, DetectorInput::default())).unwrap();
    assert_eq!((o.states[&1], o.states[&2]), (Green, Red));
    let o = e.step(&detector(2.0, 99, hit())).unwrap();
    assert_eq!(o.states[&1], Green);
    // Occupancy alone (no front end) places the call on 2.
    let occupied = DetectorInput {
        occupancy: 0.4,
        ..DetectorInput::default()
    };
    e.step(&detector(3.0, 20, occupied)).unwrap();
    // Port 10 extends green 1 through t = 6; gap-out 2 s later.
    for t in 4..=6 {
        assert_eq!(e.step(&detector(t as f64, 10, hit())).unwrap().states[&1], Green);
    }
    assert_eq!(e.step(&at(7.0)).unwrap().states[&1], Green);
    assert_eq!(e.step(&at(8.0)).unwrap().states[&1], Amber);

    // A 5 s jump is one step of dt = 50: yellow ends, but the fresh red clearance starts at 0
    // and is not finished in the same step.
    let o = e.step(&at(13.0)).unwrap();
    assert_eq!(o.time, 13.0);
    assert_eq!((o.states[&1], o.states[&2]), (Red, Red));
    // Next 2 s step finishes red clearance and starts 2.
    let o = e.step(&at(15.0)).unwrap();
    assert_eq!((o.states[&1], o.states[&2]), (Red, Green));
    match e.step(&at(12.9)) {
        Err(EngineError::BadTime { expected, .. }) => {
            assert_eq!(expected, "a tenth of a second after 15")
        }
        other => panic!("{other:?}"),
    }
}
