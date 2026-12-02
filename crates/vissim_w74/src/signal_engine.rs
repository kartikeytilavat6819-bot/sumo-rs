//! One signal-control interface over the VAP ([`crate::vap_runtime`]) and RBC
//! ([`crate::rbc_runtime`]) runtimes: typed inputs (time, detectors, calls) in,
//! signal-group displays out.
//!
//! Time is the simulation second at the end of the step. VAP advances one
//! controller tick (1 / VAP_Frequency s) per step; RBC advances by the elapsed
//! tenths of a second. A step time that does not land on the engine's time grid
//! is an error, never rounded silently.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::rbc_runtime::{Interval, PhaseConfig, RbcRuntime, RuntimeError, StepInputs};
use crate::vap::{Pua, SignalDisplay, VapError, VapProgram};
use crate::vap_runtime::{ControllerConfig, DetectorInput, VapRuntime};

/// Inputs of one engine step.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EngineInputs {
    /// Simulation second at the end of this step.
    pub time: f64,
    /// Detector measurements of the last step, by detector port.
    pub detectors: BTreeMap<u32, DetectorInput>,
    /// Signal groups with an external call (e.g. pedestrian push button).
    pub calls: BTreeSet<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EngineOutput {
    pub time: f64,
    /// Display of every signal group, by signal group number.
    pub states: BTreeMap<u32, SignalDisplay>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EngineError {
    Vap(VapError),
    Rbc(RuntimeError),
    /// `time` is not the engine's next grid point (VAP) or not after the last one (RBC).
    BadTime {
        expected: String,
        got: f64,
    },
    /// VAP logic sees calls only through detectors.
    CallsUnsupported,
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EngineError::Vap(e) => write!(f, "VAP: {e}"),
            EngineError::Rbc(e) => write!(f, "RBC: {e:?}"),
            EngineError::BadTime { expected, got } => {
                write!(f, "step time {got} is not {expected}")
            }
            EngineError::CallsUnsupported => {
                write!(f, "VAP signal control takes calls only through detectors")
            }
        }
    }
}

impl std::error::Error for EngineError {}

/// RBC interval as a Vissim display. Both red intervals show red.
pub fn interval_display(i: Interval) -> SignalDisplay {
    match i {
        Interval::Green => SignalDisplay::Green,
        Interval::Yellow => SignalDisplay::Amber,
        Interval::Red | Interval::RedClearance => SignalDisplay::Red,
    }
}

/// Whole steps of `1/per_s` seconds in `time`, if `time` lies on that grid.
fn grid(time: f64, per_s: u64) -> Option<u64> {
    let x = time * per_s as f64;
    let n = x.round();
    (n >= 0.0 && (x - n).abs() < 1e-6).then_some(n as u64)
}

pub enum SignalEngine<'p> {
    Vap {
        rt: VapRuntime<'p>,
        freq: u64,
        tick: u64,
    },
    Rbc {
        rt: RbcRuntime,
        /// Detector port -> signal group it actuates.
        detector_groups: BTreeMap<u32, u32>,
    },
}

impl<'p> SignalEngine<'p> {
    pub fn vap(
        program: &'p VapProgram,
        pua: Pua,
        config: ControllerConfig,
    ) -> Result<Self, EngineError> {
        Ok(SignalEngine::Vap {
            freq: program.frequency.max(1) as u64,
            rt: VapRuntime::new(program, pua, config).map_err(EngineError::Vap)?,
            tick: 0,
        })
    }

    pub fn rbc(
        phases: Vec<PhaseConfig>,
        detector_groups: BTreeMap<u32, u32>,
    ) -> Result<Self, EngineError> {
        Ok(SignalEngine::Rbc {
            rt: RbcRuntime::new(phases).map_err(EngineError::Rbc)?,
            detector_groups,
        })
    }

    pub fn step(&mut self, inputs: &EngineInputs) -> Result<EngineOutput, EngineError> {
        match self {
            SignalEngine::Vap { rt, freq, tick } => {
                if !inputs.calls.is_empty() {
                    return Err(EngineError::CallsUnsupported);
                }
                if grid(inputs.time, *freq) != Some(*tick + 1) {
                    return Err(EngineError::BadTime {
                        expected: format!("{}", (*tick + 1) as f64 / *freq as f64),
                        got: inputs.time,
                    });
                }
                let out = rt.step(&inputs.detectors).map_err(EngineError::Vap)?;
                *tick += 1;
                Ok(EngineOutput {
                    time: out.time,
                    states: out.displays,
                })
            }
            SignalEngine::Rbc {
                rt,
                detector_groups,
            } => {
                let now = rt.time();
                let dt = match grid(inputs.time, 10) {
                    Some(t) if t > now && t - now <= u64::from(u32::MAX) => (t - now) as u32,
                    _ => {
                        return Err(EngineError::BadTime {
                            expected: format!("a tenth of a second after {}", now as f64 / 10.0),
                            got: inputs.time,
                        });
                    }
                };
                let mut actuated: BTreeSet<u32> = inputs.calls.clone();
                for (port, d) in &inputs.detectors {
                    if d.front_ends > 0 || d.occupancy > 0.0 {
                        if let Some(&sg) = detector_groups.get(port) {
                            actuated.insert(sg);
                        }
                    }
                }
                let actuated: Vec<u32> = actuated.into_iter().collect();
                let out = rt
                    .step(&StepInputs {
                        dt,
                        actuated: &actuated,
                    })
                    .map_err(EngineError::Rbc)?;
                Ok(EngineOutput {
                    time: rt.time() as f64 / 10.0,
                    states: out
                        .iter()
                        .map(|o| (o.sg_id, interval_display(o.interval)))
                        .collect(),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vap::SignalDisplay::{Amber, Green, Red, RedAmber};
    use crate::vap::{parse_pua, parse_vap};
    use crate::vap_runtime::SgTiming;

    const PUA: &str = "$SIGNAL_GROUPS\n$\n K1 1\n K2 2\n$STAGES\n$\nstage_1 K1\nred K2\nstage_2 K2\nred K1\n\
        $STARTING_STAGE\n$\nstage_1\n\
        $INTERSTAGE ----\nlength [s]  : 3\nfrom stage : 1\nto stage : 2\n$- - -\n K1 -127 0\n K2 3 127\n\
        $END\n";

    fn at(time: f64) -> EngineInputs {
        EngineInputs {
            time,
            ..EngineInputs::default()
        }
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
    fn vap_engine_matches_vap_runtime() {
        // Same program and expectations as vap_runtime::interstage_switches_stages.
        let p = parse_vap(
            "PROGRAM p; IF Stage_active(1) AND (Stage_duration(1) >= 2) THEN Interstage(1, 2) END.",
        )
        .unwrap();
        let config = ControllerConfig {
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
        };
        let mut e = SignalEngine::vap(&p, parse_pua(PUA).unwrap(), config).unwrap();
        let expected = [
            (Green, Red),
            (Amber, Red),
            (Amber, Red),
            (Red, Red),
            (Red, RedAmber),
            (Red, Green),
        ];
        for (k, (k1, k2)) in expected.into_iter().enumerate() {
            let out = e.step(&at((k + 1) as f64)).unwrap();
            assert_eq!(out.time, (k + 1) as f64);
            assert_eq!((out.states[&1], out.states[&2]), (k1, k2), "step {}", k + 1);
        }
        // Off-grid time and calls are rejected without advancing.
        assert!(matches!(e.step(&at(6.0)), Err(EngineError::BadTime { .. })));
        let mut call = at(7.0);
        call.calls.insert(1);
        assert_eq!(e.step(&call), Err(EngineError::CallsUnsupported));
        assert_eq!(e.step(&at(7.0)).unwrap().time, 7.0);
    }

    #[test]
    fn rbc_engine_calls_and_detectors() {
        let cfg = vec![phase(1, 0, 0, true), phase(2, 0, 0, false)];
        // Detector port 20 actuates group 2.
        let mut e = SignalEngine::rbc(cfg.clone(), [(20, 2)].into_iter().collect()).unwrap();
        let det = |time| EngineInputs {
            time,
            detectors: [(
                20,
                DetectorInput {
                    front_ends: 1,
                    ..DetectorInput::default()
                },
            )]
            .into_iter()
            .collect(),
            ..EngineInputs::default()
        };
        // Same sequence as rbc_runtime::gap_out_after_min_green, call via detector.
        let o1 = e.step(&det(1.0)).unwrap();
        assert_eq!((o1.time, o1.states[&1], o1.states[&2]), (1.0, Green, Red));
        for t in 2..=5 {
            assert_eq!(e.step(&at(t as f64)).unwrap().states[&1], Green);
        }
        assert_eq!(e.step(&at(6.0)).unwrap().states[&1], Amber);
        // Yellow 3 s then red clearance 2 s (both Red) then 2 green.
        assert_eq!(e.step(&at(9.0)).unwrap().states[&1], Red);
        assert_eq!(e.step(&at(11.0)).unwrap().states[&2], Green);
        assert!(matches!(
            e.step(&at(11.0)),
            Err(EngineError::BadTime { .. })
        ));
        assert!(matches!(
            e.step(&at(11.05)),
            Err(EngineError::BadTime { .. })
        ));

        // An explicit call behaves like a detector hit; unmapped ports are ignored.
        let mut a = SignalEngine::rbc(cfg.clone(), BTreeMap::new()).unwrap();
        let mut b = SignalEngine::rbc(cfg, [(20, 2)].into_iter().collect()).unwrap();
        let mut call = at(1.0);
        call.calls.insert(2);
        assert_eq!(a.step(&call).unwrap(), b.step(&det(1.0)).unwrap());
        assert_eq!(a.step(&at(6.0)).unwrap().states[&1], Amber);
        let mut c = SignalEngine::rbc(
            vec![phase(1, 0, 0, true), phase(2, 0, 0, false)],
            BTreeMap::new(),
        )
        .unwrap();
        c.step(&det(1.0)).unwrap();
        assert_eq!(c.step(&at(6.0)).unwrap().states[&1], Green); // no call: rests in green
    }

    #[test]
    fn interval_mapping() {
        assert_eq!(interval_display(Interval::Green), Green);
        assert_eq!(interval_display(Interval::Yellow), Amber);
        assert_eq!(interval_display(Interval::Red), Red);
        assert_eq!(interval_display(Interval::RedClearance), Red);
    }
}
