//! Typed adapter from SUMO-like signal inputs into [`crate::signal_engine::SignalEngine`].
//!
//! Adds no control behaviour. SUMO-shaped data (string detector ids, `SUMOTime`
//! milliseconds, occupancy in percent, `-1` for "no vehicle") is converted into
//! [`EngineInputs`]; the engine's signal-group displays are written back as a SUMO
//! traffic-light state string (one `LinkState` char per link index).
//!
//! SUMO has no push buttons or VAP-style detector ports, so the readings come
//! through the [`SumoSignalSource`] trait.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::signal_engine::{EngineError, EngineInputs, SignalEngine};
use crate::vap::SignalDisplay;
use crate::vap_runtime::DetectorInput;

/// One step of an inductive loop (`MSInductLoop` / TraCI `inductionloop`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SumoLoopReading {
    /// Vehicles whose front entered the loop during the step (from `getVehicleData` entry times).
    pub entered: u32,
    /// Vehicles whose rear left the loop during the step.
    pub left: u32,
    /// Seconds the vehicle currently on the loop has been there, 0 if empty.
    pub occupied_for: f64,
    /// `getTimeSinceDetection()`: 0 while occupied.
    pub time_since_detection: f64,
    /// `getLastStepOccupancy()` in percent.
    pub occupancy_pct: f64,
    /// `getLastStepMeanSpeed()` in m/s, -1 if no vehicle.
    pub mean_speed: f64,
    /// `getLastStepMeanLength()` in m, -1 if no vehicle.
    pub mean_length: f64,
}

impl From<SumoLoopReading> for DetectorInput {
    fn from(r: SumoLoopReading) -> Self {
        DetectorInput {
            front_ends: r.entered,
            rear_ends: r.left,
            occupancy: r.occupied_for,
            headway: r.time_since_detection,
            occup_rate: r.occupancy_pct / 100.0,
            // SUMO's -1 "no vehicle" sentinel reads as 0.
            velocity: r.mean_speed.max(0.0),
            veh_length: r.mean_length.max(0.0),
        }
    }
}

/// SUMO-side objects the engine needs but SUMO does not model as such.
pub trait SumoSignalSource {
    /// Readings of the last step, by SUMO detector id.
    fn loop_readings(&self) -> BTreeMap<String, SumoLoopReading>;
    /// Ids of signal calls (e.g. pedestrian push buttons) active in the last step.
    fn calls(&self) -> BTreeSet<String>;
}

/// Static wiring between SUMO ids and engine numbers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SumoSignalMap {
    /// SUMO detector id -> engine detector port.
    pub detector_ports: BTreeMap<String, u32>,
    /// SUMO call id -> signal group it calls.
    pub call_groups: BTreeMap<String, u32>,
    /// Signal group of each SUMO link index (`tlLogic` state position).
    pub link_groups: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AdapterError {
    Engine(EngineError),
    UnknownDetector(String),
    UnknownCall(String),
    /// A link's signal group is missing from the engine output.
    UnknownGroup {
        link: usize,
        group: u32,
    },
}

impl fmt::Display for AdapterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AdapterError::Engine(e) => write!(f, "{e}"),
            AdapterError::UnknownDetector(id) => write!(f, "detector '{id}' has no port"),
            AdapterError::UnknownCall(id) => write!(f, "call '{id}' has no signal group"),
            AdapterError::UnknownGroup { link, group } => {
                write!(
                    f,
                    "link {link}: signal group {group} not in controller output"
                )
            }
        }
    }
}

impl std::error::Error for AdapterError {}

/// Vissim display as a SUMO `LinkState` char.
/// SUMO has no flashing green/red: those show their steady colour.
pub fn link_state(d: SignalDisplay) -> char {
    match d {
        SignalDisplay::Green | SignalDisplay::GreenFlashing => 'G',
        SignalDisplay::Amber | SignalDisplay::GreenAmber => 'y',
        SignalDisplay::RedAmber => 'u',
        SignalDisplay::Red
        | SignalDisplay::RedFlashing
        | SignalDisplay::RedGreenFlashing
        | SignalDisplay::OffRed => 'r',
        SignalDisplay::AmberFlashing => 'o',
        SignalDisplay::Off => 'O',
    }
}

/// SUMO step inputs -> engine inputs. `time_ms` is the `SUMOTime` at the end of the step.
pub fn engine_inputs(
    map: &SumoSignalMap,
    time_ms: i64,
    source: &impl SumoSignalSource,
) -> Result<EngineInputs, AdapterError> {
    let mut detectors = BTreeMap::new();
    for (id, r) in source.loop_readings() {
        let port = map
            .detector_ports
            .get(&id)
            .ok_or_else(|| AdapterError::UnknownDetector(id.clone()))?;
        detectors.insert(*port, DetectorInput::from(r));
    }
    let mut calls = BTreeSet::new();
    for id in source.calls() {
        let sg = map
            .call_groups
            .get(&id)
            .ok_or_else(|| AdapterError::UnknownCall(id.clone()))?;
        calls.insert(*sg);
    }
    Ok(EngineInputs {
        time: time_ms as f64 / 1000.0,
        detectors,
        calls,
    })
}

/// SUMO-facing wrapper: one [`SignalEngine`] step per SUMO step.
pub struct SumoSignalAdapter<'p> {
    pub engine: SignalEngine<'p>,
    pub map: SumoSignalMap,
}

impl SumoSignalAdapter<'_> {
    /// Steps the engine and returns the SUMO state string (e.g. `"GGrr"`).
    pub fn step(
        &mut self,
        time_ms: i64,
        source: &impl SumoSignalSource,
    ) -> Result<String, AdapterError> {
        let inputs = engine_inputs(&self.map, time_ms, source)?;
        let out = self.engine.step(&inputs).map_err(AdapterError::Engine)?;
        self.map
            .link_groups
            .iter()
            .enumerate()
            .map(|(link, &group)| {
                out.states
                    .get(&group)
                    .map(|&d| link_state(d))
                    .ok_or(AdapterError::UnknownGroup { link, group })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rbc_runtime::PhaseConfig;
    use crate::vap::{parse_pua, parse_vap};
    use crate::vap_runtime::{ControllerConfig, SgTiming};

    #[derive(Default)]
    struct Src {
        loops: BTreeMap<String, SumoLoopReading>,
        calls: BTreeSet<String>,
    }

    impl SumoSignalSource for Src {
        fn loop_readings(&self) -> BTreeMap<String, SumoLoopReading> {
            self.loops.clone()
        }
        fn calls(&self) -> BTreeSet<String> {
            self.calls.clone()
        }
    }

    const PUA: &str = "$SIGNAL_GROUPS\n$\n K1 1\n K2 2\n$STAGES\n$\nstage_1 K1\nred K2\nstage_2 K2\nred K1\n\
        $STARTING_STAGE\n$\nstage_1\n\
        $INTERSTAGE ----\nlength [s]  : 3\nfrom stage : 1\nto stage : 2\n$- - -\n K1 -127 0\n K2 3 127\n\
        $END\n";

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

    #[test]
    fn loop_reading_conversion() {
        let d = DetectorInput::from(SumoLoopReading {
            entered: 2,
            left: 1,
            occupied_for: 0.5,
            time_since_detection: 0.0,
            occupancy_pct: 40.0,
            mean_speed: -1.0,
            mean_length: 4.5,
        });
        assert_eq!((d.front_ends, d.rear_ends, d.occupancy), (2, 1, 0.5));
        assert_eq!((d.occup_rate, d.velocity, d.veh_length), (0.4, 0.0, 4.5));
    }

    #[test]
    fn vap_path() {
        // Same program and expectations as signal_engine::vap_engine_matches_vap_runtime.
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
        let mut a = SumoSignalAdapter {
            engine: SignalEngine::vap(&p, parse_pua(PUA).unwrap(), config).unwrap(),
            map: SumoSignalMap {
                link_groups: vec![1, 1, 2],
                ..SumoSignalMap::default()
            },
        };
        let src = Src::default();
        let got: Vec<String> = (1..=6).map(|s| a.step(s * 1000, &src).unwrap()).collect();
        assert_eq!(got, ["GGr", "yyr", "yyr", "rrr", "rru", "rrG"]);
        // Off-grid SUMO time is rejected by the engine.
        assert!(matches!(
            a.step(6500, &src),
            Err(AdapterError::Engine(EngineError::BadTime { .. }))
        ));
    }

    #[test]
    fn rbc_path() {
        let map = SumoSignalMap {
            detector_ports: [("det_2".to_string(), 20)].into_iter().collect(),
            call_groups: [("ped_2".to_string(), 2)].into_iter().collect(),
            link_groups: vec![1, 2],
        };
        let rbc = |map: &SumoSignalMap| SumoSignalAdapter {
            engine: SignalEngine::rbc(
                vec![phase(1, true), phase(2, false)],
                [(20, 2)].into_iter().collect(),
            )
            .unwrap(),
            map: map.clone(),
        };
        let idle = Src::default();

        // Detector hit on group 2 (same sequence as signal_engine::rbc_engine_calls_and_detectors).
        let mut a = rbc(&map);
        let mut hit = Src::default();
        hit.loops.insert(
            "det_2".into(),
            SumoLoopReading {
                entered: 1,
                ..SumoLoopReading::default()
            },
        );
        assert_eq!(a.step(1000, &hit).unwrap(), "Gr");
        for t in 2..=5 {
            assert_eq!(a.step(t * 1000, &idle).unwrap(), "Gr");
        }
        assert_eq!(a.step(6000, &idle).unwrap(), "yr");
        assert_eq!(a.step(9000, &idle).unwrap(), "rr");
        assert_eq!(a.step(11000, &idle).unwrap(), "rG");

        // A push-button call behaves like the detector hit.
        let mut b = rbc(&map);
        let mut call = Src::default();
        call.calls.insert("ped_2".into());
        assert_eq!(b.step(1000, &call).unwrap(), "Gr");
        assert_eq!(b.step(6000, &idle).unwrap(), "yr");

        // Unknown ids and groups are errors, not silently dropped.
        let mut c = rbc(&map);
        let mut bad = Src::default();
        bad.loops.insert("nope".into(), SumoLoopReading::default());
        assert_eq!(
            c.step(1000, &bad),
            Err(AdapterError::UnknownDetector("nope".into()))
        );
        let mut bad = Src::default();
        bad.calls.insert("nope".into());
        assert_eq!(
            c.step(1000, &bad),
            Err(AdapterError::UnknownCall("nope".into()))
        );
        c.map.link_groups.push(9);
        assert_eq!(
            c.step(1000, &idle),
            Err(AdapterError::UnknownGroup { link: 2, group: 9 })
        );
    }

    #[test]
    fn display_mapping() {
        use SignalDisplay::*;
        let all = [
            Amber,
            AmberFlashing,
            GreenAmber,
            Green,
            GreenFlashing,
            RedGreenFlashing,
            Red,
            RedFlashing,
            RedAmber,
            OffRed,
            Off,
        ];
        let s: String = all.into_iter().map(link_state).collect();
        assert_eq!(s, "yoyGGrrrurO");
    }
}
