//! Integration tests for the VAP path through the public API only:
//! `parse_vap` / `parse_pua` -> `VapRuntime` / `SignalEngine` -> signal-group displays.

use std::collections::{BTreeMap, BTreeSet};

use vissim_w74::signal_engine::{EngineError, EngineInputs, SignalEngine};
use vissim_w74::vap::SignalDisplay::{self, Amber, Green, Red, RedAmber};
use vissim_w74::vap::{VapError, parse_pua, parse_vap};
use vissim_w74::vap_runtime::{ControllerConfig, DetectorInput, SgTiming, VapRuntime};

/// The Proj1 sample (8-phase actuated VAP + PUA) kept verbatim in vap.rs, whose
/// `fixtures` module is test-private; read it from the source text instead.
fn fixture(name: &str) -> &'static str {
    let src = include_str!("../src/vap.rs");
    let head = format!("pub const {name}: &str = r##\"");
    let body = &src[src.find(&head).expect("fixture in vap.rs") + head.len()..];
    &body[..body.find("\"##").expect("fixture end")]
}

/// Two groups, two stages, full interstage 1->2 and partial interstage 12 (manual 5).
const MANUAL_PUA: &str = "$SIGNAL_GROUPS\n$\n K1 1\n K2 2\n$STAGES\n$\nstage_1 K1\nred K2\nstage_2 K2\nred K1\n\
    $STARTING_STAGE\n$\nstage_1\n\
    $INTERSTAGE ----\nlength [s]  : 3\nfrom stage : 1\nto stage : 2\n$- - -\n K1 -127 0\n K2 3 127\n\
    $INTERSTAGE ----\nInterstage_number : 12\nlength : 10\nfrom stage : 2\nto stage : 1\n$- - -\n K1 5 127\n K2 -127 0\n\
    $END\n";

const PROJ1_PORTS: [u32; 8] = [11, 21, 31, 41, 51, 61, 71, 81];

fn proj1_config() -> ControllerConfig {
    let timing = SgTiming {
        amber: 3.0,
        red_amber: 0.0,
        min_green: 5.0,
        min_red: 0.0,
    };
    ControllerConfig {
        timings: (1..=8).map(|n| (n, timing)).collect(),
        detectors: PROJ1_PORTS.into_iter().collect(),
    }
}

/// Empty approaches: every headway long enough to gap out, no detector hits.
fn proj1_idle_inputs() -> BTreeMap<u32, DetectorInput> {
    PROJ1_PORTS
        .iter()
        .map(|&p| {
            let d = DetectorInput {
                headway: 10.0,
                ..DetectorInput::default()
            };
            (p, d)
        })
        .collect()
}

fn two_group_config(k1: SgTiming, k2: SgTiming) -> ControllerConfig {
    ControllerConfig {
        timings: [(1, k1), (2, k2)].into_iter().collect(),
        detectors: BTreeSet::new(),
    }
}

fn at(time: f64) -> EngineInputs {
    EngineInputs {
        time,
        ..EngineInputs::default()
    }
}

// ------------------------------------------------------------------ sample program

#[test]
fn sample_program_and_pua_parse() {
    let p = parse_vap(fixture("PROJ1_VAP")).unwrap();
    assert_eq!(p.name, "actuated_8_3inc");
    assert_eq!(p.frequency, 10);
    assert_eq!(p.constants, vec![("calldelay".to_string(), 4.0)]);
    assert_eq!(p.subroutines.len(), 5);

    let pua = parse_pua(fixture("PROJ1_PUA")).unwrap();
    let labels: Vec<(&str, u32)> = pua
        .signal_groups
        .iter()
        .map(|g| (g.label.as_str(), g.number))
        .collect();
    assert_eq!(
        labels,
        [
            ("k1", 1),
            ("k2", 2),
            ("k3", 3),
            ("k4", 4),
            ("k5", 5),
            ("k6", 6),
            ("k7", 7),
            ("k8", 8)
        ]
    );
    assert_eq!(pua.stages.len(), 8);
    assert_eq!(pua.starting_stages, vec![2, 6]);
    let igm = pua.intergreen.as_ref().expect("$IGM section");
    assert_eq!(igm.len(), 8);
    assert_eq!(igm[1][3], 5); // K2 -> K4
    assert_eq!(igm[0][0], -127);
}

#[test]
fn sample_program_through_signal_engine_steps_stages() {
    let p = parse_vap(fixture("PROJ1_VAP")).unwrap();
    let pua = parse_pua(fixture("PROJ1_PUA")).unwrap();
    let mut e = SignalEngine::vap(&p, pua, proj1_config()).unwrap();
    let detectors = proj1_idle_inputs();
    let mut out = Vec::new();
    for k in 1..=200u32 {
        let inputs = EngineInputs {
            time: k as f64 / 10.0,
            detectors: detectors.clone(),
            ..EngineInputs::default()
        };
        let o = e.step(&inputs).unwrap();
        assert_eq!(o.time, k as f64 / 10.0);
        assert_eq!(o.states.len(), 8);
        out.push(o);
    }
    let sg = |tick: usize, g: u32| out[tick - 1].states[&g];

    // Starting stages 2 and 6: K2/K6 green, everything else red.
    for g in 1..=8 {
        let want = if g == 2 || g == 6 { Green } else { Red };
        assert_eq!(sg(1, g), want, "sg {g} at tick 1");
    }
    // Min green 5 s (counted from the first call), then both gap out: amber for 3 s, then red.
    assert_eq!((sg(50, 2), sg(50, 6)), (Green, Green));
    assert_eq!((sg(51, 2), sg(51, 6)), (Amber, Amber));
    assert_eq!(sg(80, 2), Amber);
    assert_eq!((sg(81, 2), sg(81, 6)), (Red, Red));
    // Intergreen K2->K4 (5 s after green end at tick 101) plus the 4 s LPI timer.
    assert_eq!(sg(140, 4), Red);
    assert_eq!(sg(141, 4), Green);
    // K8 shares the LPI timer, restarted by K4 at tick 141.
    assert_eq!(sg(180, 8), Red);
    assert_eq!(sg(181, 8), Green);
    assert_eq!(
        (sg(200, 4), sg(200, 8), sg(200, 2), sg(200, 1)),
        (Green, Green, Red, Red)
    );

    // Displays only change through legal sequences (Green -> Amber -> Red -> Green with red_amber 0).
    for g in 1..=8 {
        let mut prev = sg(1, g);
        for tick in 2..=200 {
            let cur = sg(tick, g);
            let ok =
                cur == prev || matches!((prev, cur), (Green, Amber) | (Amber, Red) | (Red, Green));
            assert!(ok, "sg {g}: {prev:?} -> {cur:?} at tick {tick}");
            prev = cur;
        }
    }
}

#[test]
fn signal_engine_matches_vap_runtime_and_is_deterministic() {
    let p = parse_vap(fixture("PROJ1_VAP")).unwrap();
    let pua = parse_pua(fixture("PROJ1_PUA")).unwrap();
    let detectors = proj1_idle_inputs();

    let mut rt = VapRuntime::new(&p, pua.clone(), proj1_config()).unwrap();
    let direct: Vec<(f64, BTreeMap<u32, SignalDisplay>)> = (0..150)
        .map(|_| {
            let o = rt.step(&detectors).unwrap();
            (o.time, o.displays)
        })
        .collect();

    let engine_run = || -> Vec<(f64, BTreeMap<u32, SignalDisplay>)> {
        let mut e = SignalEngine::vap(&p, pua.clone(), proj1_config()).unwrap();
        (1..=150u32)
            .map(|k| {
                let o = e
                    .step(&EngineInputs {
                        time: k as f64 / 10.0,
                        detectors: detectors.clone(),
                        ..EngineInputs::default()
                    })
                    .unwrap();
                (o.time, o.states)
            })
            .collect()
    };
    let a = engine_run();
    assert_eq!(a, direct);
    assert_eq!(engine_run(), a);
}

#[test]
fn sample_program_reacts_to_detector_call() {
    // A call on K2's detector (port 21) keeps the identical idle run from
    // matching exactly: the logic must read the detector input.
    let p = parse_vap(fixture("PROJ1_VAP")).unwrap();
    let pua = parse_pua(fixture("PROJ1_PUA")).unwrap();
    let idle = proj1_idle_inputs();
    let mut busy = idle.clone();
    busy.insert(
        21,
        DetectorInput {
            front_ends: 1,
            rear_ends: 1,
            occupancy: 0.5,
            headway: 0.0,
            ..DetectorInput::default()
        },
    );
    let run = |inputs: &BTreeMap<u32, DetectorInput>| -> Vec<BTreeMap<u32, SignalDisplay>> {
        let mut rt = VapRuntime::new(&p, pua.clone(), proj1_config()).unwrap();
        (0..200)
            .map(|_| rt.step(inputs).unwrap().displays)
            .collect()
    };
    let (quiet, called) = (run(&idle), run(&busy));
    assert_eq!(quiet[0], called[0]); // same starting stages
    assert_ne!(quiet, called);
}

// ------------------------------------------------------------------ signal-group transitions

#[test]
fn sg_requests_respect_min_times_and_transition_displays() {
    // K1: min green 3 s, amber 1 s. K2: min red 2 s, red-amber 1 s. VAP_Frequency 1.
    let p = parse_vap(
        "PROGRAM p; Sg_red(1); Sg_green(2); \
         v_dr := Desired_state(1, red); v_cg := Current_state(1, green); \
         v_tg := T_green(2); v_s1 := Stage_active(1); v_s2 := Stage_active(2).",
    )
    .unwrap();
    let pua = parse_pua(MANUAL_PUA).unwrap();
    let config = two_group_config(
        SgTiming {
            amber: 1.0,
            min_green: 3.0,
            ..SgTiming::default()
        },
        SgTiming {
            red_amber: 1.0,
            min_red: 2.0,
            ..SgTiming::default()
        },
    );
    let mut e = SignalEngine::vap(&p, pua, config).unwrap();
    // (K1, K2, Current_state(1, green), T_green(2), Stage_active(1), Stage_active(2))
    // Timers read 0 at the first call (the starting displays begin there).
    let expected = [
        (Green, Red, 1.0, 0.0, 1.0, 0.0), // both requests held by min green / min red
        (Green, Red, 1.0, 0.0, 1.0, 0.0), // still held: K2 red 1 s, K1 green 1 s
        (Green, RedAmber, 1.0, 0.0, 0.0, 0.0), // K2 min red over
        (Amber, Green, 0.0, 0.0, 0.0, 1.0), // K1 min green over, K2 red-amber over
        (Red, Green, 0.0, 1.0, 0.0, 1.0),
        (Red, Green, 0.0, 2.0, 0.0, 1.0),
    ];
    for (k, (k1, k2, cg, tg, s1, s2)) in expected.into_iter().enumerate() {
        let t = (k + 1) as f64;
        let out = e.step(&at(t)).unwrap();
        assert_eq!(out.time, t);
        assert_eq!((out.states[&1], out.states[&2]), (k1, k2), "t={t}");
        let SignalEngine::Vap { rt, .. } = &e else {
            panic!("VAP engine")
        };
        let m = rt.machine();
        assert_eq!(m.var("v_dr"), 1.0, "t={t}");
        assert_eq!(
            (m.var("v_cg"), m.var("v_tg"), m.var("v_s1"), m.var("v_s2")),
            (cg, tg, s1, s2),
            "t={t}"
        );
    }
}

#[test]
fn set_sg_direct_switches_without_transition() {
    let p = parse_vap("PROGRAM p; IF NOT done THEN Set_sg_direct(1, red); Set_sg_direct(2, green); done := 1 END.")
        .unwrap();
    let pua = parse_pua(MANUAL_PUA).unwrap();
    let config = two_group_config(
        SgTiming {
            amber: 3.0,
            min_green: 10.0,
            ..SgTiming::default()
        },
        SgTiming {
            red_amber: 2.0,
            min_red: 10.0,
            ..SgTiming::default()
        },
    );
    let mut rt = VapRuntime::new(&p, pua, config).unwrap();
    let none = BTreeMap::new();
    for _ in 0..3 {
        let out = rt.step(&none).unwrap();
        assert_eq!((out.displays[&1], out.displays[&2]), (Red, Green));
    }
}

#[test]
fn interstage_runs_through_engine() {
    let p = parse_vap(
        "PROGRAM p; ia := Interstage_active(1, 2); \
         IF Stage_active(1) AND (Stage_duration(1) >= 2) THEN Interstage(1, 2) END; \
         il := Interstage_length(1, 2).",
    )
    .unwrap();
    let pua = parse_pua(MANUAL_PUA).unwrap();
    let config = two_group_config(
        SgTiming {
            amber: 2.0,
            ..SgTiming::default()
        },
        SgTiming {
            red_amber: 1.0,
            ..SgTiming::default()
        },
    );
    let mut e = SignalEngine::vap(&p, pua, config).unwrap();
    let expected = [
        (Green, Red, 0.0),
        (Amber, Red, 0.0), // interstage starts, K1 green end at second 0
        (Amber, Red, 1.0),
        (Red, Red, 1.0),
        (Red, RedAmber, 0.0), // K2 red end at second 3, interstage over
        (Red, Green, 0.0),
        (Red, Green, 0.0),
    ];
    for (k, (k1, k2, ia)) in expected.into_iter().enumerate() {
        let t = (k + 1) as f64;
        let out = e.step(&at(t)).unwrap();
        assert_eq!((out.states[&1], out.states[&2]), (k1, k2), "t={t}");
        let SignalEngine::Vap { rt, .. } = &e else {
            panic!("VAP engine")
        };
        assert_eq!(rt.machine().var("ia"), ia, "t={t}");
        assert_eq!(rt.machine().var("il"), 3.0, "t={t}");
    }
}

#[test]
fn detector_impulse_memory_and_counters() {
    let p =
        parse_vap("PROGRAM p; a := Presence(5); b := Front_ends(5); o := Occupancy(5).").unwrap();
    let pua = parse_pua(MANUAL_PUA).unwrap();
    let config = ControllerConfig {
        detectors: [5].into_iter().collect(),
        ..ControllerConfig::default()
    };
    let mut rt = VapRuntime::new(&p, pua, config).unwrap();
    let hit: BTreeMap<u32, DetectorInput> = [(
        5,
        DetectorInput {
            front_ends: 2,
            occupancy: 0.4,
            ..DetectorInput::default()
        },
    )]
    .into_iter()
    .collect();
    rt.step(&hit).unwrap();
    let m = rt.machine();
    assert_eq!((m.var("a"), m.var("b"), m.var("o")), (1.0, 2.0, 0.4));
    rt.step(&BTreeMap::new()).unwrap();
    let m = rt.machine();
    // Presence was read: impulse cleared. Front_ends keeps counting; occupancy is per step.
    assert_eq!((m.var("a"), m.var("b"), m.var("o")), (0.0, 2.0, 0.0));
    rt.step(&hit).unwrap();
    assert_eq!(rt.machine().var("b"), 4.0);
}

// ------------------------------------------------------------------ error cases

#[test]
fn parse_errors() {
    let vap = |src: &str| parse_vap(src).unwrap_err();
    assert!(matches!(
        vap("PROGRAM p; GOTO x."),
        VapError::Unsupported { .. }
    ));
    assert!(matches!(
        vap("PROGRAM p; x := Foo(1)."),
        VapError::Syntax { .. }
    ));
    assert!(matches!(
        vap("PROGRAM p; x := Current_state(1, blue)."),
        VapError::Syntax { .. }
    ));
    assert!(matches!(vap("PROGRAM p; x := 1"), VapError::Syntax { .. }));
    let e = vap("PROGRAM p; x := Foo(1).");
    assert!(e.to_string().starts_with("VAP line 1: "), "{e}");

    assert!(matches!(
        parse_pua("$SIGNAL_GROUPS\n$\nK1 1\n"),
        Err(VapError::Pua { .. })
    ));
    assert!(matches!(
        parse_pua("$STAGES\n$\nstage_1 K9\n$END"),
        Err(VapError::Pua { .. })
    ));
    assert!(matches!(
        parse_pua("$SIGNAL_GROUPS\n$\nK1 1\n$FRAME_PLAN\nprogram_number: 1\n$\n9 44 4\n$END\n"),
        Err(VapError::Unsupported { .. })
    ));
}

#[test]
fn construction_errors() {
    let pua = parse_pua(MANUAL_PUA).unwrap();
    // Assigning a timer variable.
    let p = parse_vap("PROGRAM p; Start(t1); t1 := 2.").unwrap();
    assert!(matches!(
        VapRuntime::new(&p, pua.clone(), ControllerConfig::default()),
        Err(VapError::Semantic(_))
    ));
    // A program constant named like a PUA signal group.
    let p = parse_vap("PROGRAM p; CONST K1 = 5; x := K1.").unwrap();
    assert!(matches!(
        SignalEngine::vap(&p, pua.clone(), ControllerConfig::default()),
        Err(EngineError::Vap(VapError::Semantic(_)))
    ));
    // PUA signal group labels are system constants holding the group number.
    let p = parse_vap("PROGRAM p; x := K2.").unwrap();
    let mut rt = VapRuntime::new(&p, pua, ControllerConfig::default()).unwrap();
    rt.step(&BTreeMap::new()).unwrap();
    assert_eq!(rt.machine().var("x"), 2.0);
}

#[test]
fn runtime_errors() {
    let pua = parse_pua(MANUAL_PUA).unwrap();
    let config = ControllerConfig {
        detectors: [5].into_iter().collect(),
        ..ControllerConfig::default()
    };
    let step_err = |src: &str, inputs: &BTreeMap<u32, DetectorInput>| {
        let p = parse_vap(src).unwrap();
        let mut rt = VapRuntime::new(&p, pua.clone(), config.clone()).unwrap();
        rt.step(inputs).unwrap_err()
    };
    let none = BTreeMap::new();
    for src in [
        "PROGRAM p; Interstage(1, 3).",  // no such interstage
        "PROGRAM p; Interstage(2, 1).",  // stage 2 is not active
        "PROGRAM p; x := Presence(9).",  // undefined detector port
        "PROGRAM p; Sg_green(3).",       // undefined signal group
        "PROGRAM p; x := Cycle_second.", // not supported by the runtime
    ] {
        assert!(
            matches!(step_err(src, &none), VapError::Runtime(_)),
            "{src}"
        );
    }
    // Inputs for a port the controller does not have.
    let stray: BTreeMap<u32, DetectorInput> = [(7, DetectorInput::default())].into_iter().collect();
    let e = step_err("PROGRAM p; x := 1.", &stray);
    assert_eq!(
        e,
        VapError::Runtime("detector port 7 is not defined".into())
    );
    assert_eq!(
        e.to_string(),
        "VAP runtime error: detector port 7 is not defined"
    );

    // Through the engine the error is wrapped.
    let p = parse_vap("PROGRAM p; Sg_green(3).").unwrap();
    let mut e = SignalEngine::vap(&p, pua, config).unwrap();
    assert!(matches!(
        e.step(&at(1.0)),
        Err(EngineError::Vap(VapError::Runtime(_)))
    ));
}

#[test]
fn engine_time_grid_and_calls() {
    let p = parse_vap(fixture("PROJ1_VAP")).unwrap();
    let pua = parse_pua(fixture("PROJ1_PUA")).unwrap();
    let mut e = SignalEngine::vap(&p, pua, proj1_config()).unwrap();
    let with_det = |time: f64| EngineInputs {
        time,
        detectors: proj1_idle_inputs(),
        ..EngineInputs::default()
    };
    // VAP_Frequency 10: the first step ends at 0.1 s.
    for bad in [0.0, 0.2, 0.15, 1.0] {
        match e.step(&with_det(bad)) {
            Err(EngineError::BadTime { expected, got }) => {
                assert_eq!((expected.as_str(), got), ("0.1", bad));
            }
            other => panic!("time {bad}: {other:?}"),
        }
    }
    let mut call = with_det(0.1);
    call.calls.insert(2);
    assert_eq!(e.step(&call), Err(EngineError::CallsUnsupported));
    assert_eq!(
        EngineError::CallsUnsupported.to_string(),
        "VAP signal control takes calls only through detectors"
    );
    // Rejected steps did not advance the engine.
    assert_eq!(e.step(&with_det(0.1)).unwrap().time, 0.1);
    assert_eq!(e.step(&with_det(0.2)).unwrap().time, 0.2);
    assert!(matches!(
        e.step(&with_det(0.2)),
        Err(EngineError::BadTime { .. })
    ));
}
