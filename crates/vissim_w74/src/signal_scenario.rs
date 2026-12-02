//! Deterministic signalized scenario runner over [`SignalEngine`] (VAP or RBC).
//!
//! A scenario is a fixed step length, a duration and a list of scripted demands
//! (detector hits or external calls over time windows). The runner steps the
//! engine on a fixed grid (`time = k * step`, never accumulated) and records the
//! signal-group display of every step plus the list of display changes.

use std::collections::BTreeMap;
use std::fmt;

use crate::signal_engine::{EngineError, EngineInputs, EngineOutput, SignalEngine};
use crate::vap::SignalDisplay;
use crate::vap_runtime::DetectorInput;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Actuation {
    /// Detector port reporting one front end and full occupancy during the step.
    Detector(u32),
    /// External call on a signal group (RBC only; VAP rejects calls).
    Call(u32),
}

/// `actuation` is active in every step whose interval `(t - step, t]` ends in `(from, until]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Demand {
    pub actuation: Actuation,
    pub from: f64,
    pub until: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scenario {
    /// Step length in seconds; must fit the engine's time grid.
    pub step: f64,
    /// Simulated seconds; runs `floor(duration / step)` steps.
    pub duration: f64,
    pub demands: Vec<Demand>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SignalChange {
    pub time: f64,
    pub sg: u32,
    pub display: SignalDisplay,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScenarioResult {
    /// One frame per step, in time order.
    pub frames: Vec<EngineOutput>,
}

impl ScenarioResult {
    /// Display changes in time then signal-group order; the first frame reports every group.
    pub fn changes(&self) -> Vec<SignalChange> {
        let mut last: BTreeMap<u32, SignalDisplay> = BTreeMap::new();
        let mut out = Vec::new();
        for f in &self.frames {
            for (&sg, &display) in &f.states {
                if last.insert(sg, display) != Some(display) {
                    out.push(SignalChange {
                        time: f.time,
                        sg,
                        display,
                    });
                }
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ScenarioError {
    /// Step length is not positive and finite, or duration is not finite / negative.
    BadScenario { step: f64, duration: f64 },
    /// Engine failed at the given step time.
    Engine { time: f64, error: EngineError },
}

impl fmt::Display for ScenarioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScenarioError::BadScenario { step, duration } => {
                write!(f, "bad scenario: step {step}, duration {duration}")
            }
            ScenarioError::Engine { time, error } => write!(f, "at {time} s: {error}"),
        }
    }
}

impl std::error::Error for ScenarioError {}

fn inputs_at(scenario: &Scenario, time: f64) -> EngineInputs {
    let mut inputs = EngineInputs {
        time,
        ..EngineInputs::default()
    };
    for d in &scenario.demands {
        if !(d.from < time && time <= d.until) {
            continue;
        }
        match d.actuation {
            Actuation::Detector(port) => {
                let e = inputs.detectors.entry(port).or_default();
                e.front_ends += 1;
                e.occupancy = scenario.step;
            }
            Actuation::Call(sg) => {
                inputs.calls.insert(sg);
            }
        }
    }
    inputs
}

/// Run `scenario` on `engine` from its current state. The engine must be fresh
/// (time 0) for the step grid to line up.
pub fn run(
    engine: &mut SignalEngine<'_>,
    scenario: &Scenario,
) -> Result<ScenarioResult, ScenarioError> {
    let (step, duration) = (scenario.step, scenario.duration);
    if !(step > 0.0 && step.is_finite() && duration >= 0.0 && duration.is_finite()) {
        return Err(ScenarioError::BadScenario { step, duration });
    }
    // Tolerance so e.g. 1.0 / 0.1 = 9.999999999999998 still gives 10 steps.
    let n = (duration / step + 1e-9).floor() as u64;
    let mut frames = Vec::with_capacity(n as usize);
    for k in 1..=n {
        let time = k as f64 * step;
        let out = engine
            .step(&inputs_at(scenario, time))
            .map_err(|error| ScenarioError::Engine { time, error })?;
        frames.push(out);
    }
    Ok(ScenarioResult { frames })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rbc_runtime::PhaseConfig;
    use crate::vap::SignalDisplay::{Amber, Green, Red, RedAmber};
    use crate::vap::{parse_pua, parse_vap};
    use crate::vap_runtime::{ControllerConfig, SgTiming};
    use std::collections::BTreeSet;

    const PUA: &str = "$SIGNAL_GROUPS\n$\n K1 1\n K2 2\n$STAGES\n$\nstage_1 K1\nred K2\nstage_2 K2\nred K1\n\
        $STARTING_STAGE\n$\nstage_1\n\
        $INTERSTAGE ----\nlength [s]  : 3\nfrom stage : 1\nto stage : 2\n$- - -\n K1 -127 0\n K2 3 127\n\
        $END\n";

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

    fn phase(sg_id: u32, recall: bool) -> PhaseConfig {
        PhaseConfig {
            sg_id,
            ring: 0,
            barrier_group: 0,
            min_green: 50,
            passage: 20,
            max_green: 200,
            yellow: 30,
            red_clearance: 20,
            recall,
        }
    }

    fn rbc() -> SignalEngine<'static> {
        SignalEngine::rbc(
            vec![phase(1, true), phase(2, false)],
            [(20, 2)].into_iter().collect(),
        )
        .unwrap()
    }

    fn scenario(duration: f64, actuation: Actuation) -> Scenario {
        Scenario {
            step: 1.0,
            duration,
            demands: vec![Demand {
                actuation,
                from: 0.0,
                until: 1.0,
            }],
        }
    }

    fn change(time: f64, sg: u32, display: SignalDisplay) -> SignalChange {
        SignalChange { time, sg, display }
    }

    #[test]
    fn vap_scenario_reports_interstage_changes() {
        // Same program and sequence as signal_engine::vap_engine_matches_vap_runtime.
        let p = parse_vap(
            "PROGRAM p; IF Stage_active(1) AND (Stage_duration(1) >= 2) THEN Interstage(1, 2) END.",
        )
        .unwrap();
        let s = Scenario {
            step: 1.0,
            duration: 6.0,
            demands: vec![],
        };
        let mut e = SignalEngine::vap(&p, parse_pua(PUA).unwrap(), vap_config()).unwrap();
        let res = run(&mut e, &s).unwrap();
        assert_eq!(res.frames.len(), 6);
        assert_eq!(
            res.changes(),
            vec![
                change(1.0, 1, Green),
                change(1.0, 2, Red),
                change(2.0, 1, Amber),
                change(4.0, 1, Red),
                change(5.0, 2, RedAmber),
                change(6.0, 2, Green),
            ]
        );
        let mut e2 = SignalEngine::vap(&p, parse_pua(PUA).unwrap(), vap_config()).unwrap();
        assert_eq!(run(&mut e2, &s).unwrap(), res);

        // VAP takes no calls; the failing step time is reported.
        let mut e3 = SignalEngine::vap(&p, parse_pua(PUA).unwrap(), vap_config()).unwrap();
        assert_eq!(
            run(&mut e3, &scenario(3.0, Actuation::Call(1))),
            Err(ScenarioError::Engine {
                time: 1.0,
                error: EngineError::CallsUnsupported
            })
        );
    }

    #[test]
    fn rbc_scenario_matches_direct_engine_steps() {
        let s = scenario(12.0, Actuation::Detector(20));
        let res = run(&mut rbc(), &s).unwrap();

        let mut direct = rbc();
        for (k, f) in res.frames.iter().enumerate() {
            let t = (k + 1) as f64;
            assert_eq!(f, &direct.step(&inputs_at(&s, t)).unwrap());
            assert_eq!(f.time, t);
        }
        // Gap-out after min green, as in signal_engine::rbc_engine_calls_and_detectors.
        for t in 1..=5 {
            assert_eq!(res.frames[t - 1].states[&1], Green);
        }
        assert_eq!(res.frames[5].states[&1], Amber);
        assert_eq!(res.changes()[2], change(6.0, 1, Amber));

        // A call behaves like the mapped detector; no demand keeps group 1 green.
        assert_eq!(
            run(&mut rbc(), &scenario(12.0, Actuation::Call(2))).unwrap(),
            res
        );
        let idle = run(
            &mut rbc(),
            &Scenario {
                step: 1.0,
                duration: 12.0,
                demands: vec![],
            },
        )
        .unwrap();
        assert!(idle.frames.iter().all(|f| f.states[&1] == Green));
        assert_eq!(idle.changes().len(), 2);
    }

    #[test]
    fn demand_window_and_fractional_steps() {
        let s = Scenario {
            step: 0.1,
            duration: 1.0,
            demands: vec![Demand {
                actuation: Actuation::Detector(20),
                from: 0.2,
                until: 0.4,
            }],
        };
        let active: Vec<bool> = (1..=10)
            .map(|k| inputs_at(&s, k as f64 * 0.1).detectors.contains_key(&20))
            .collect();
        assert_eq!(
            active,
            [
                false, false, true, true, false, false, false, false, false, false
            ]
        );
        assert_eq!(inputs_at(&s, 0.3).detectors[&20].occupancy, 0.1);
        assert_eq!(run(&mut rbc(), &s).unwrap().frames.len(), 10);
    }

    #[test]
    fn bad_scenarios_are_rejected() {
        for (step, duration) in [
            (0.0, 1.0),
            (f64::NAN, 1.0),
            (1.0, -1.0),
            (1.0, f64::INFINITY),
        ] {
            let s = Scenario {
                step,
                duration,
                demands: vec![],
            };
            assert!(matches!(
                run(&mut rbc(), &s),
                Err(ScenarioError::BadScenario { .. })
            ));
        }
        // Off-grid step for RBC (tenths of a second) is an engine error.
        let s = Scenario {
            step: 0.05,
            duration: 1.0,
            demands: vec![],
        };
        assert!(matches!(
            run(&mut rbc(), &s),
            Err(ScenarioError::Engine {
                error: EngineError::BadTime { .. },
                ..
            })
        ));
    }
}
