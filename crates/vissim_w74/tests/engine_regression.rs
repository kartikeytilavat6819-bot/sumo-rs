//! Regression tests over the public engine API: W74 step and safety (secure) gap,
//! signal engine (VAP and RBC), pedestrian step/runtime and the engine_api handlers.

use std::collections::{BTreeMap, BTreeSet};

use vissim_w74::acceleration_builder::{OtherVehicle, SubjectVehicle};
use vissim_w74::engine_api::{
    ApiError, PedestrianStepRequest, RbcRunRequest, RbcStepRequest, VapRunRequest, VapStepRequest,
    handle_pedestrian_step, handle_rbc_run, handle_rbc_step, handle_vap_run, handle_vap_step,
};
use vissim_w74::pedestrian::SocialForceParams;
use vissim_w74::pedestrian_population::{Agent, AgentPopulation, GridSpec};
use vissim_w74::pedestrian_runtime::PedestrianRuntime;
use vissim_w74::pedestrian_step::{self, Motion, StepConfig, Wall};
use vissim_w74::rbc_runtime::{Interval, PhaseConfig, RbcRuntime, RuntimeError};
use vissim_w74::signal_engine::{EngineError, EngineInputs, SignalEngine, interval_display};
use vissim_w74::slot13::{Slot13Inputs, Slot13Outcome, slot13};
use vissim_w74::step::{StepInputs, StepSource, step};
use vissim_w74::vap::SignalDisplay::{Amber, Green, Red, RedAmber};
use vissim_w74::vap::{VapError, parse_pua, parse_vap};
use vissim_w74::vap_runtime::{ControllerConfig, DetectorInput, SgTiming, VapRuntime};
use vissim_w74::{FollowingBehavior, approximate_gross_safety_distance, get_w74_ax_add_internal};

// ------------------------------------------------------------------ W74 step

const SUBJECT: SubjectVehicle = SubjectVehicle {
    route_coord: 10.0,
    min_acceleration: -5.0,
    direction_flag: 0,
};
const OTHER: OtherVehicle = OtherVehicle {
    vehicle_type: 1,
    route_coord: 20.0,
    speed: 0.0,
};

fn step_inputs(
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
        subject: SUBJECT,
        other: OTHER,
        speed_limit,
        zs: 1.0,
        recovery_flag: true,
        emergency_decel,
        max_accel,
        code01: None,
    }
}

fn slot_outcome(state: [f64; 7], speed_limit: f64) -> Slot13Outcome {
    slot13(Slot13Inputs {
        behavior_flag: false,
        vehicle_params: (0.5, 0.5),
        state,
        value_callback: |_| 6.0,
        callback_context: 0.0,
        subject: SUBJECT,
        other: OTHER,
        speed_limit,
        zs: 1.0,
        recovery_flag: true,
        code01: None,
    })
}

const CANDIDATE_STATE: [f64; 7] = [5.0, 100.0, 4.0, 2.0, 0.0, 1.0, 0.0];
const ACCEL_STATE: [f64; 7] = [1.0, 0.0, 4.0, 2.0, 3.0, 5.0, 0.0];

#[test]
fn w74_step_candidate_matches_slot13() {
    let Slot13Outcome::Candidate(r) = slot_outcome(CANDIDATE_STATE, 30.0) else {
        panic!("expected candidate");
    };
    let out = step(step_inputs(CANDIDATE_STATE, 30.0, 10.0, 10.0), || {
        panic!("fallback must not run")
    });
    assert_eq!(out.state_code, 3);
    assert_eq!(out.source, StepSource::Candidate);
    assert_eq!(out.acceleration, r.d_accel.clamp(-10.0, 10.0));
}

#[test]
fn w74_step_acceleration_matches_slot13() {
    let Slot13Outcome::Acceleration(r) = slot_outcome(ACCEL_STATE, 30.0) else {
        panic!("expected acceleration");
    };
    let out = step(step_inputs(ACCEL_STATE, 30.0, 10.0, 10.0), || {
        panic!("fallback must not run")
    });
    assert_eq!(out.state_code, 4);
    assert_eq!(out.source, StepSource::Acceleration);
    assert_eq!(out.acceleration, r.acceleration.clamp(-10.0, 10.0));
}

#[test]
fn w74_step_fallback_and_clamp() {
    // speed_limit 1.0 routes slot13 to an unsupported path.
    assert!(matches!(
        slot_outcome(CANDIDATE_STATE, 1.0),
        Slot13Outcome::Unsupported { .. }
    ));
    let out = step(step_inputs(CANDIDATE_STATE, 1.0, 2.0, 5.0), || 3.5);
    assert_eq!((out.state_code, out.source, out.acceleration), (0, StepSource::Fallback, 3.5));
    let hi = step(step_inputs(CANDIDATE_STATE, 1.0, 2.0, 5.0), || 100.0);
    assert_eq!(hi.acceleration, 5.0);
    let lo = step(step_inputs(CANDIDATE_STATE, 1.0, 2.0, 5.0), || -100.0);
    assert_eq!(lo.acceleration, -2.0);
}

#[test]
fn w74_step_is_deterministic() {
    for state in [CANDIDATE_STATE, ACCEL_STATE] {
        let a = step(step_inputs(state, 30.0, 10.0, 10.0), || 0.0);
        let b = step(step_inputs(state, 30.0, 10.0, 10.0), || 0.0);
        assert_eq!(a, b);
    }
}

// ------------------------------------------------------------------ W74 safety (secure) gap

const BEHAVIOR: FollowingBehavior = FollowingBehavior {
    ax: 2.0,
    speed_coef: 1.5,
    const_term: 2.0,
};

#[test]
fn secure_gap_reference_values() {
    // min = 2*z + (ax - 1) + L; comfort = sqrt(v) * (coef*z + c) * scale.
    let d = approximate_gross_safety_distance(10.0, 0.25, 4.5, &BEHAVIOR, None, 1.0);
    assert_eq!((d.min, d.comfort, d.max, d.scale), (25.5, 8.5, 34.0, 1.0));
    assert_eq!(get_w74_ax_add_internal(10.0, &BEHAVIOR, None), 21.0);

    let ov = FollowingBehavior {
        ax: 3.0,
        speed_coef: 2.0,
        const_term: 1.0,
    };
    let d = approximate_gross_safety_distance(10.0, 1.0, 4.5, &BEHAVIOR, Some(&ov), 1.0);
    assert_eq!((d.min, d.comfort, d.max), (26.5, 21.0, 47.5));
    assert_eq!(get_w74_ax_add_internal(10.0, &BEHAVIOR, Some(&ov)), 22.0);
}

#[test]
fn secure_gap_clamps_and_is_monotone_in_speed() {
    // vfactor <= 0.1 is raised to 0.1; negative minimum gap is clamped to 0.
    let low = FollowingBehavior { ax: 0.5, ..BEHAVIOR };
    let d = approximate_gross_safety_distance(0.0, 0.0, 4.5, &low, None, 2.0);
    assert_eq!(d.min, 4.5);
    assert_eq!(d.comfort, 0.1f64.sqrt() * (1.5 * 0.0 + 2.0) * 2.0);
    assert_eq!(d.max, d.min + d.comfort);
    // Negative comfort term is clamped to 0.
    let neg = FollowingBehavior {
        const_term: -100.0,
        ..BEHAVIOR
    };
    assert_eq!(
        approximate_gross_safety_distance(1.0, 1.0, 4.5, &neg, None, 1.0).comfort,
        0.0
    );
    let mut prev = f64::NEG_INFINITY;
    for v in 0..40 {
        let d = approximate_gross_safety_distance(v as f64, 1.0, 4.5, &BEHAVIOR, None, 1.0);
        assert!(d.max > prev && d.min <= d.max);
        prev = d.max;
    }
}

// ------------------------------------------------------------------ signal engine: VAP

const PUA: &str = "$SIGNAL_GROUPS\n$\n K1 1\n K2 2\n$STAGES\n$\nstage_1 K1\nred K2\nstage_2 K2\nred K1\n\
    $STARTING_STAGE\n$\nstage_1\n\
    $INTERSTAGE ----\nlength [s]  : 3\nfrom stage : 1\nto stage : 2\n$- - -\n K1 -127 0\n K2 3 127\n\
    $END\n";
const VAP: &str = "PROGRAM p; ia := Interstage_active(1, 2); \
    IF Stage_active(1) AND (Stage_duration(1) >= 2) THEN Interstage(1, 2) END.";

fn vap_config() -> ControllerConfig {
    ControllerConfig {
        timings: [
            (
                1,
                SgTiming {
                    amber: 2.0,
                    ..SgTiming::default()
                },
            ),
            (
                2,
                SgTiming {
                    red_amber: 1.0,
                    ..SgTiming::default()
                },
            ),
        ]
        .into_iter()
        .collect(),
        detectors: BTreeSet::new(),
    }
}

const VAP_EXPECTED: [(vissim_w74::vap::SignalDisplay, vissim_w74::vap::SignalDisplay); 6] = [
    (Green, Red),
    (Amber, Red),
    (Amber, Red),
    (Red, Red),
    (Red, RedAmber),
    (Red, Green),
];

fn at(time: f64) -> EngineInputs {
    EngineInputs {
        time,
        ..EngineInputs::default()
    }
}

#[test]
fn signal_engine_vap_interstage_sequence() {
    let p = parse_vap(VAP).unwrap();
    let mut e = SignalEngine::vap(&p, parse_pua(PUA).unwrap(), vap_config()).unwrap();
    for (k, (k1, k2)) in VAP_EXPECTED.into_iter().enumerate() {
        let t = (k + 1) as f64;
        let out = e.step(&at(t)).unwrap();
        assert_eq!(out.time, t);
        assert_eq!((out.states[&1], out.states[&2]), (k1, k2), "t={t}");
    }
    // Off-grid / repeated time and calls are rejected without advancing.
    assert!(matches!(e.step(&at(6.0)), Err(EngineError::BadTime { .. })));
    assert!(matches!(e.step(&at(7.5)), Err(EngineError::BadTime { .. })));
    let mut call = at(7.0);
    call.calls.insert(1);
    assert_eq!(e.step(&call), Err(EngineError::CallsUnsupported));
    assert_eq!(e.step(&at(7.0)).unwrap().time, 7.0);
}

#[test]
fn signal_engine_vap_matches_api_handlers() {
    let p = parse_vap(VAP).unwrap();
    let mut e = SignalEngine::vap(&p, parse_pua(PUA).unwrap(), vap_config()).unwrap();
    let req = VapRunRequest {
        vap_source: VAP.into(),
        pua_source: PUA.into(),
        config: vap_config(),
        steps: vec![
            VapStepRequest {
                read_vars: vec!["ia".into()],
                ..VapStepRequest::default()
            };
            6
        ],
    };
    let run = handle_vap_run(&req).unwrap();
    assert_eq!(run.program, "p");
    // Stateful handler over a caller-owned runtime gives the same as the run handler.
    let mut rt = VapRuntime::new(&p, parse_pua(PUA).unwrap(), vap_config()).unwrap();
    for (k, s) in run.steps.iter().enumerate() {
        let out = e.step(&at((k + 1) as f64)).unwrap();
        assert_eq!(out.time, s.time);
        assert_eq!(out.states, s.displays);
        assert_eq!(&handle_vap_step(&mut rt, &req.steps[k]).unwrap(), s);
    }
    let ia: Vec<f64> = run.steps.iter().map(|s| s.vars["ia"]).collect();
    assert_eq!(ia, vec![0.0, 0.0, 1.0, 1.0, 0.0, 0.0]);
}

// ------------------------------------------------------------------ signal engine: RBC

fn phase(sg_id: u32, ring: usize, recall: bool) -> PhaseConfig {
    PhaseConfig {
        sg_id,
        ring,
        barrier_group: 0,
        min_green: 50,
        passage: 20,
        max_green: 200,
        yellow: 30,
        red_clearance: 20,
        recall,
    }
}

fn phases() -> Vec<PhaseConfig> {
    vec![phase(1, 0, true), phase(2, 0, false)]
}

#[test]
fn signal_engine_rbc_gap_out_sequence() {
    let mut e = SignalEngine::rbc(phases(), [(20, 2)].into_iter().collect()).unwrap();
    let mut hit = at(1.0);
    hit.detectors.insert(
        20,
        DetectorInput {
            front_ends: 1,
            ..DetectorInput::default()
        },
    );
    let o = e.step(&hit).unwrap();
    assert_eq!((o.time, o.states[&1], o.states[&2]), (1.0, Green, Red));
    for t in 2..=5 {
        assert_eq!(e.step(&at(t as f64)).unwrap().states[&1], Green);
    }
    assert_eq!(e.step(&at(6.0)).unwrap().states[&1], Amber);
    assert_eq!(e.step(&at(9.0)).unwrap().states[&1], Red);
    assert_eq!(e.step(&at(11.0)).unwrap().states[&2], Green);
    assert!(matches!(e.step(&at(11.0)), Err(EngineError::BadTime { .. })));
    assert!(matches!(e.step(&at(11.05)), Err(EngineError::BadTime { .. })));
}

#[test]
fn signal_engine_rbc_matches_api_handlers() {
    let steps: Vec<RbcStepRequest> = (1..=12)
        .map(|s| RbcStepRequest {
            dt: 10,
            actuated: if s == 1 { vec![2] } else { vec![] },
        })
        .collect();
    let run = handle_rbc_run(&RbcRunRequest {
        phases: phases(),
        steps: steps.clone(),
    })
    .unwrap();
    let mut e = SignalEngine::rbc(phases(), BTreeMap::new()).unwrap();
    let mut rt = RbcRuntime::new(phases()).unwrap();
    for (k, r) in run.iter().enumerate() {
        let mut inp = at((k + 1) as f64);
        inp.calls.extend(steps[k].actuated.iter().copied());
        let out = e.step(&inp).unwrap();
        assert_eq!(out.time, r.time as f64 / 10.0);
        let mapped: BTreeMap<u32, _> = r
            .outputs
            .iter()
            .map(|o| (o.sg_id, interval_display(o.interval)))
            .collect();
        assert_eq!(out.states, mapped);
        assert_eq!(&handle_rbc_step(&mut rt, &steps[k]).unwrap(), r);
    }
    assert_eq!(run[4].outputs[0].interval, Interval::Green);
    assert_eq!(run[5].outputs[0].interval, Interval::Yellow);
    assert_eq!(run[5].time, 60);
}

#[test]
fn signal_engine_and_api_report_bad_rbc_config() {
    let bad = vec![phase(1, 4, false)];
    let err = RuntimeError::RingOutOfRange { sg_id: 1, ring: 4 };
    assert!(matches!(
        SignalEngine::rbc(bad.clone(), BTreeMap::new()),
        Err(EngineError::Rbc(ref e)) if *e == err
    ));
    assert_eq!(
        handle_rbc_run(&RbcRunRequest {
            phases: bad,
            steps: vec![]
        }),
        Err(ApiError::Rbc(err))
    );
}

#[test]
fn api_reports_vap_errors() {
    let mut req = VapRunRequest {
        vap_source: "PROGRAM p; x := Presence(9).".into(),
        pua_source: PUA.into(),
        config: vap_config(),
        steps: vec![VapStepRequest::default()],
    };
    assert!(matches!(
        handle_vap_run(&req),
        Err(ApiError::Vap(VapError::Runtime(_)))
    ));
    req.pua_source = "garbage".into();
    assert!(matches!(handle_vap_run(&req), Err(ApiError::Vap(_))));
}

// ------------------------------------------------------------------ pedestrians

const P: SocialForceParams = SocialForceParams {
    ap: 2.0,
    bp: 0.3,
    as_: 10.0,
    bs: 0.2,
    lambda: 0.5,
};

fn cfg(dt: f64) -> StepConfig {
    StepConfig {
        dt,
        tau: 0.5,
        radius: 0.2,
        cutoff_distance: 3.0,
        goal_radius: 0.1,
        mean_force: None,
    }
}

fn agent(id: u64, pos: [f64; 2], parameters: usize) -> Agent {
    Agent {
        pos,
        value_0x30: 0.0,
        cell: (0, 0),
        group_0x70: 0,
        flag_0x108: false,
        desired_speed: 1.34,
        ctor_scale: 1.0,
        parameters,
        id,
        kind: 0,
    }
}

/// Two agents walking towards each other, 1 m apart so they interact from the first step.
fn crowd() -> (AgentPopulation, Vec<Motion>) {
    let mut pop = AgentPopulation::new(GridSpec {
        origin: [-10.0, -10.0],
        cell_size: [2.0, 2.0],
        nx: 10,
        ny: 10,
    });
    pop.add_agent(agent(7, [-0.5, 0.1], 0));
    pop.add_agent(agent(9, [0.5, -0.1], 0));
    let motion = vec![
        Motion {
            vel: [0.0, 0.0],
            goal: [5.0, 0.0],
        },
        Motion {
            vel: [0.0, 0.0],
            goal: [-5.0, 0.0],
        },
    ];
    (pop, motion)
}

fn walls() -> Vec<Wall> {
    vec![Wall {
        a: [-5.0, 1.0],
        b: [5.0, 1.0],
    }]
}

#[test]
fn pedestrian_step_lone_agent_goal_force() {
    let mut pop = AgentPopulation::new(GridSpec {
        origin: [-10.0, -10.0],
        cell_size: [2.0, 2.0],
        nx: 10,
        ny: 10,
    });
    pop.add_agent(agent(7, [0.0, 0.0], 0));
    let mut motion = vec![Motion {
        vel: [0.0, 0.0],
        goal: [10.0, 0.0],
    }];
    pedestrian_step::step(&mut pop, &mut motion, &[P], &[], &cfg(0.1));
    let v = (10.0 * (1.34 / 10.0) - 0.0) * (1.0 / 0.5) * 0.1;
    assert_eq!(motion[0].vel, [v, 0.0]);
    // x = v dt + F dt^2 / 2 with F = v / dt (binary integrator), so x = 0.15 v.
    assert!((pop.agents[0].pos[0] - 0.15 * v).abs() < 1e-12);
    assert_eq!(pop.agents[0].cell, (5, 5));
}

#[test]
fn pedestrian_handler_matches_direct_step_with_neighbors_and_walls() {
    let (mut p1, mut m1) = crowd();
    let (mut p2, mut m2) = crowd();
    let req = PedestrianStepRequest {
        params: vec![P],
        walls: walls(),
        config: cfg(0.1),
        steps: 20,
    };
    let res = handle_pedestrian_step(&mut p1, &mut m1, &req).unwrap();
    for _ in 0..20 {
        pedestrian_step::step(&mut p2, &mut m2, &[P], &walls(), &cfg(0.1));
    }
    assert_eq!(res.agents.len(), 2);
    for (k, s) in res.agents.iter().enumerate() {
        assert_eq!(s.id, p2.agents[k].id);
        assert_eq!(s.pos, p2.agents[k].pos);
        assert_eq!(s.vel, m2[k].vel);
        assert_eq!(s.cell, p2.agents[k].cell);
        // Speed clamp: |v| <= 1.3 * 1.34.
        assert!((s.vel[0] * s.vel[0] + s.vel[1] * s.vel[1]).sqrt() <= 1.3 * 1.34 + 1e-12);
        // Wall at y = 1 keeps everyone below it.
        assert!(s.pos[1] < 1.0);
    }
    // Agents pushed apart laterally: 7 starts above 9 and stays above.
    assert!(res.agents[0].pos[1] > res.agents[1].pos[1]);
}

#[test]
fn pedestrian_handler_rejects_bad_requests_without_stepping() {
    let req = |steps| PedestrianStepRequest {
        params: vec![P],
        walls: vec![],
        config: cfg(0.1),
        steps,
    };
    let (mut pop, mut m) = crowd();
    let start = pop.agents[0].pos;
    assert!(matches!(
        handle_pedestrian_step(&mut pop, &mut m[..1], &req(1)),
        Err(ApiError::Pedestrian(_))
    ));
    let mut r = req(1);
    r.params.clear();
    assert!(matches!(
        handle_pedestrian_step(&mut pop, &mut m, &r),
        Err(ApiError::Pedestrian(_))
    ));
    let mut r = req(1);
    r.config.tau = 0.0;
    assert!(handle_pedestrian_step(&mut pop, &mut m, &r).is_err());
    let mut r = req(1);
    r.config.dt = f64::INFINITY;
    assert!(handle_pedestrian_step(&mut pop, &mut m, &r).is_err());
    pop.grid = None;
    assert!(handle_pedestrian_step(&mut pop, &mut m, &req(1)).is_err());
    assert_eq!(pop.agents[0].pos, start);
    assert_eq!(m[0].vel, [0.0, 0.0]);
}

#[test]
fn pedestrian_runtime_matches_handler_and_resets() {
    let (p, m) = crowd();
    let mut rt = PedestrianRuntime::new(p, m, vec![P], walls(), cfg(99.0));
    let start = rt.frame();
    assert_eq!(start.time, 0.0);
    assert_eq!(start.ids, vec![7, 9]);
    assert_eq!(start.speeds, vec![0.0, 0.0]);

    let (mut p2, mut m2) = crowd();
    let one = PedestrianStepRequest {
        params: vec![P],
        walls: walls(),
        config: cfg(0.2),
        steps: 1,
    };
    let mut time = 0.0;
    let mut frames = Vec::new();
    for _ in 0..10 {
        let f = rt.step(0.2).unwrap();
        let r = handle_pedestrian_step(&mut p2, &mut m2, &one).unwrap();
        time += 0.2;
        assert_eq!(f.time, time);
        assert_eq!(f.positions, r.agents.iter().map(|a| a.pos).collect::<Vec<_>>());
        let speeds: Vec<f64> = r
            .agents
            .iter()
            .map(|a| (a.vel[0] * a.vel[0] + a.vel[1] * a.vel[1]).sqrt())
            .collect();
        assert_eq!(f.speeds, speeds);
        assert_eq!(f.goals, vec![[5.0, 0.0], [-5.0, 0.0]]);
        frames.push(f);
    }
    assert_eq!(rt.population().agents.len(), 2);

    // Bad dt leaves state untouched.
    let before = rt.frame();
    assert!(matches!(rt.step(0.0), Err(ApiError::Pedestrian(_))));
    assert!(rt.step(-0.1).is_err());
    assert_eq!(rt.frame(), before);

    // Reset replays the identical trajectory.
    rt.reset();
    assert_eq!(rt.frame(), start);
    for f in &frames {
        assert_eq!(&rt.step(0.2).unwrap(), f);
    }
}
