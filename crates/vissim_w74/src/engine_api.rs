//! Typed request/response structs and pure handler functions for the VAP, RBC and
//! pedestrian engines. No transport, no serialization: a server layer maps its wire
//! format onto these types and calls the handlers.
//!
//! Stateful handlers (`handle_*_step`) advance a runtime the caller owns; stateless
//! handlers (`handle_*_run`) build the runtime from the request and run it to the end.

use std::collections::BTreeMap;
use std::fmt;

use crate::pedestrian::SocialForceParams;
use crate::pedestrian_population::AgentPopulation;
use crate::pedestrian_step::{self, Motion, StepConfig, Wall};
use crate::rbc_runtime::{PhaseConfig, RbcRuntime, RuntimeError, SignalGroupOutput, StepInputs};
use crate::vap::{SignalDisplay, VapError, parse_pua, parse_vap};
use crate::vap_runtime::{ControllerConfig, DetectorInput, VapRuntime};

#[derive(Debug, Clone, PartialEq)]
pub enum ApiError {
    Vap(VapError),
    Rbc(RuntimeError),
    /// Request rejected before it reached the pedestrian step (which would panic).
    Pedestrian(String),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::Vap(e) => write!(f, "{e}"),
            ApiError::Rbc(e) => write!(f, "{e:?}"),
            ApiError::Pedestrian(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for ApiError {}

impl From<VapError> for ApiError {
    fn from(e: VapError) -> Self {
        ApiError::Vap(e)
    }
}

impl From<RuntimeError> for ApiError {
    fn from(e: RuntimeError) -> Self {
        ApiError::Rbc(e)
    }
}

// ------------------------------------------------------------------ VAP

#[derive(Debug, Clone, PartialEq, Default)]
pub struct VapStepRequest {
    /// Detector measurements of this step, by port; missing ports read as empty.
    pub detectors: BTreeMap<u32, DetectorInput>,
    /// Logic variables to report after the step (case-insensitive, 0 if never assigned).
    pub read_vars: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VapStepResponse {
    pub time: f64,
    pub displays: BTreeMap<u32, SignalDisplay>,
    pub vars: BTreeMap<String, f64>,
}

pub fn handle_vap_step(
    rt: &mut VapRuntime<'_>,
    req: &VapStepRequest,
) -> Result<VapStepResponse, ApiError> {
    let out = rt.step(&req.detectors)?;
    let vars = req
        .read_vars
        .iter()
        .map(|n| (n.clone(), rt.machine().var(n)))
        .collect();
    Ok(VapStepResponse {
        time: out.time,
        displays: out.displays,
        vars,
    })
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct VapRunRequest {
    pub vap_source: String,
    pub pua_source: String,
    pub config: ControllerConfig,
    /// One entry per controller step (1 / VAP_Frequency s).
    pub steps: Vec<VapStepRequest>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VapRunResponse {
    pub program: String,
    pub steps: Vec<VapStepResponse>,
}

/// Parse both files, bind them to the config and run every requested step.
pub fn handle_vap_run(req: &VapRunRequest) -> Result<VapRunResponse, ApiError> {
    let program = parse_vap(&req.vap_source)?;
    let pua = parse_pua(&req.pua_source)?;
    let mut rt = VapRuntime::new(&program, pua, req.config.clone())?;
    let steps = req
        .steps
        .iter()
        .map(|s| handle_vap_step(&mut rt, s))
        .collect::<Result<_, _>>()?;
    Ok(VapRunResponse {
        program: program.name.clone(),
        steps,
    })
}

// ------------------------------------------------------------------ RBC

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RbcStepRequest {
    /// Step length in tenths of a second.
    pub dt: u32,
    /// Signal groups whose detectors report presence during this step.
    pub actuated: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RbcStepResponse {
    /// Controller time in tenths of a second.
    pub time: u64,
    pub outputs: Vec<SignalGroupOutput>,
}

pub fn handle_rbc_step(
    rt: &mut RbcRuntime,
    req: &RbcStepRequest,
) -> Result<RbcStepResponse, ApiError> {
    let outputs = rt.step(&StepInputs {
        dt: req.dt,
        actuated: &req.actuated,
    })?;
    Ok(RbcStepResponse {
        time: rt.time(),
        outputs,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RbcRunRequest {
    pub phases: Vec<PhaseConfig>,
    pub steps: Vec<RbcStepRequest>,
}

pub fn handle_rbc_run(req: &RbcRunRequest) -> Result<Vec<RbcStepResponse>, ApiError> {
    let mut rt = RbcRuntime::new(req.phases.clone())?;
    req.steps
        .iter()
        .map(|s| handle_rbc_step(&mut rt, s))
        .collect()
}

// ------------------------------------------------------------------ pedestrians

#[derive(Debug, Clone, PartialEq)]
pub struct PedestrianStepRequest {
    /// Indexed by `Agent::parameters`.
    pub params: Vec<SocialForceParams>,
    pub walls: Vec<Wall>,
    pub config: StepConfig,
    /// Number of `pedestrian_step::step` calls to run.
    pub steps: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PedestrianState {
    pub id: u64,
    pub pos: [f64; 2],
    pub vel: [f64; 2],
    pub cell: (i32, i32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PedestrianStepResponse {
    /// In `AgentPopulation::agents` order.
    pub agents: Vec<PedestrianState>,
}

/// Validate what `pedestrian_step::step` would panic or divide by zero on, then run it.
pub fn handle_pedestrian_step(
    pop: &mut AgentPopulation,
    motion: &mut [Motion],
    req: &PedestrianStepRequest,
) -> Result<PedestrianStepResponse, ApiError> {
    let bad =
        |m: String| -> Result<PedestrianStepResponse, ApiError> { Err(ApiError::Pedestrian(m)) };
    if motion.len() != pop.agents.len() {
        return bad(format!(
            "{} motion entries for {} agents",
            motion.len(),
            pop.agents.len()
        ));
    }
    let Some(grid) = &pop.grid else {
        return bad("population grid is not set".into());
    };
    if !(grid.cell_size[0] > 0.0 && grid.cell_size[1] > 0.0) {
        return bad("grid cell size must be positive".into());
    }
    if let Some(a) = pop.agents.iter().find(|a| a.parameters >= req.params.len()) {
        return bad(format!(
            "agent {} uses parameter set {} of {}",
            a.id,
            a.parameters,
            req.params.len()
        ));
    }
    let c = &req.config;
    if !(c.dt > 0.0 && c.dt.is_finite()) {
        return bad(format!("dt must be positive, got {}", c.dt));
    }
    if !(c.tau > 0.0 && c.tau.is_finite()) {
        return bad(format!("tau must be positive, got {}", c.tau));
    }
    for _ in 0..req.steps {
        pedestrian_step::step(pop, motion, &req.params, &req.walls, c);
    }
    Ok(PedestrianStepResponse {
        agents: pop
            .agents
            .iter()
            .zip(motion.iter())
            .map(|(a, m)| PedestrianState {
                id: a.id,
                pos: a.pos,
                vel: m.vel,
                cell: a.cell,
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pedestrian_population::{Agent, GridSpec};
    use crate::rbc_runtime::Interval;
    use crate::vap::SignalDisplay::{Amber, Green, Red, RedAmber};
    use crate::vap_runtime::SgTiming;

    const PUA: &str = "$SIGNAL_GROUPS\n$\n K1 1\n K2 2\n$STAGES\n$\nstage_1 K1\nred K2\nstage_2 K2\nred K1\n\
        $STARTING_STAGE\n$\nstage_1\n\
        $INTERSTAGE ----\nlength [s]  : 3\nfrom stage : 1\nto stage : 2\n$- - -\n K1 -127 0\n K2 3 127\n\
        $END\n";

    fn vap_request(steps: usize) -> VapRunRequest {
        VapRunRequest {
            vap_source: "PROGRAM p; ia := Interstage_active(1, 2); \
                IF Stage_active(1) AND (Stage_duration(1) >= 2) THEN Interstage(1, 2) END."
                .into(),
            pua_source: PUA.into(),
            config: ControllerConfig {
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
                ..ControllerConfig::default()
            },
            steps: vec![
                VapStepRequest {
                    read_vars: vec!["IA".into()],
                    ..VapStepRequest::default()
                };
                steps
            ],
        }
    }

    #[test]
    fn vap_run_matches_runtime_interstage_sequence() {
        let res = handle_vap_run(&vap_request(6)).unwrap();
        assert_eq!(res.program, "p");
        // Same expectations as vap_runtime::tests::interstage_switches_stages.
        let expected = [
            (Green, Red, 0.0),
            (Amber, Red, 0.0),
            (Amber, Red, 1.0),
            (Red, Red, 1.0),
            (Red, RedAmber, 0.0),
            (Red, Green, 0.0),
        ];
        for (k, (s, (k1, k2, ia))) in res.steps.iter().zip(expected).enumerate() {
            assert_eq!(s.time, (k + 1) as f64);
            assert_eq!((s.displays[&1], s.displays[&2]), (k1, k2), "step {}", k + 1);
            assert_eq!(s.vars["IA"], ia, "step {}", k + 1);
        }
        assert_eq!(handle_vap_run(&vap_request(6)).unwrap(), res);
    }

    #[test]
    fn vap_errors_are_reported() {
        let mut req = vap_request(1);
        req.vap_source = "PROGRAM p; x := Presence(9).".into();
        assert!(matches!(
            handle_vap_run(&req),
            Err(ApiError::Vap(VapError::Runtime(_)))
        ));
        req.pua_source = "garbage".into();
        assert!(matches!(handle_vap_run(&req), Err(ApiError::Vap(_))));
        let mut req = vap_request(1);
        req.steps[0].detectors.insert(7, DetectorInput::default());
        assert!(matches!(
            handle_vap_run(&req),
            Err(ApiError::Vap(VapError::Runtime(_)))
        ));
    }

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

    #[test]
    fn rbc_run_matches_direct_runtime() {
        let phases = vec![phase(1, 0, 0, true), phase(2, 0, 0, false)];
        let steps: Vec<RbcStepRequest> = (1..=6)
            .map(|s| RbcStepRequest {
                dt: 10,
                actuated: if s == 1 { vec![2] } else { vec![] },
            })
            .collect();
        let res = handle_rbc_run(&RbcRunRequest {
            phases: phases.clone(),
            steps: steps.clone(),
        })
        .unwrap();
        let mut rt = RbcRuntime::new(phases).unwrap();
        for (r, s) in res.iter().zip(&steps) {
            let direct = rt
                .step(&StepInputs {
                    dt: s.dt,
                    actuated: &s.actuated,
                })
                .unwrap();
            assert_eq!(r.outputs, direct);
            assert_eq!(r.time, rt.time());
        }
        // Gap-out after min green (5 s), as in rbc_runtime::tests::gap_out_after_min_green.
        assert_eq!(res[4].outputs[0].interval, Interval::Green);
        assert_eq!(res[5].outputs[0].interval, Interval::Yellow);
        assert_eq!(res[5].time, 60);
    }

    #[test]
    fn rbc_bad_config_is_reported() {
        let req = RbcRunRequest {
            phases: vec![phase(1, 4, 0, false)],
            steps: vec![],
        };
        assert_eq!(
            handle_rbc_run(&req),
            Err(ApiError::Rbc(RuntimeError::RingOutOfRange {
                sg_id: 1,
                ring: 4
            }))
        );
    }

    const P: SocialForceParams = SocialForceParams {
        ap: 2.0,
        bp: 0.3,
        as_: 10.0,
        bs: 0.2,
        lambda: 0.5,
    };

    fn ped_request(steps: u32) -> PedestrianStepRequest {
        PedestrianStepRequest {
            params: vec![P],
            walls: vec![],
            config: StepConfig {
                dt: 0.1,
                tau: 0.5,
                radius: 0.2,
                cutoff_distance: 3.0,
                goal_radius: 0.1,
                mean_force: None,
            },
            steps,
        }
    }

    fn one_agent(parameters: usize) -> (AgentPopulation, Vec<Motion>) {
        let mut pop = AgentPopulation::new(GridSpec {
            origin: [-10.0, -10.0],
            cell_size: [2.0, 2.0],
            nx: 10,
            ny: 10,
        });
        pop.add_agent(Agent {
            pos: [0.0, 0.0],
            value_0x30: 0.0,
            cell: (0, 0),
            group_0x70: 0,
            flag_0x108: false,
            desired_speed: 1.34,
            ctor_scale: 1.0,
            parameters,
            id: 7,
            kind: 0,
        });
        let motion = vec![Motion {
            vel: [0.0, 0.0],
            goal: [10.0, 0.0],
        }];
        (pop, motion)
    }

    #[test]
    fn pedestrian_step_reports_state() {
        let (mut pop, mut motion) = one_agent(0);
        let res = handle_pedestrian_step(&mut pop, &mut motion, &ped_request(1)).unwrap();
        // Same value as pedestrian_step::tests::lone_agent_accelerates_to_goal.
        let v = (10.0 * (1.34 / 10.0) - 0.0) * (1.0 / 0.5) * 0.1;
        // x = v dt + F dt^2 / 2 with F = v / dt, so x = 0.15 v (the binary integrator).
        let x = res.agents[0].pos[0];
        assert!((x - 0.15 * v).abs() < 1e-12, "{x}");
        assert_eq!(
            res.agents,
            vec![PedestrianState {
                id: 7,
                pos: [x, 0.0],
                vel: [v, 0.0],
                cell: (5, 5),
            }]
        );
        let res0 = handle_pedestrian_step(&mut pop, &mut motion, &ped_request(0)).unwrap();
        assert_eq!(res0, res);
    }

    #[test]
    fn pedestrian_rejects_requests_that_would_panic() {
        let err = |pop: &mut AgentPopulation, m: &mut [Motion], r: &PedestrianStepRequest| {
            matches!(
                handle_pedestrian_step(pop, m, r),
                Err(ApiError::Pedestrian(_))
            )
        };
        let (mut pop, mut motion) = one_agent(1);
        assert!(err(&mut pop, &mut motion, &ped_request(1)));
        let (mut pop, _) = one_agent(0);
        assert!(err(&mut pop, &mut [], &ped_request(1)));
        let (mut pop, mut motion) = one_agent(0);
        let mut r = ped_request(1);
        r.config.tau = 0.0;
        assert!(err(&mut pop, &mut motion, &r));
        let mut r = ped_request(1);
        r.config.dt = f64::NAN;
        assert!(err(&mut pop, &mut motion, &r));
        pop.grid = None;
        assert!(err(&mut pop, &mut motion, &ped_request(1)));
        assert_eq!(pop.agents[0].pos, [0.0, 0.0]); // nothing ran
    }
}
