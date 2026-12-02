//! VISSIM VAP / RBC signal control as a SUMO traffic light program (no C++ counterpart).
//!
//! A `<tlLogic>` whose programID is `vissimW74Vap` or `vissimW74Rbc` is built as this logic
//! (see `NLJunctionControlBuilder::close_traffic_light_logic`). Every simulation step it reads
//! the configured induction loops, steps `vissim_w74::sumo_signal_adapter::SumoSignalAdapter`
//! and writes the resulting state string to the controlled links.
//!
//! Configuration (`<param>` children of the `<tlLogic>`):
//! - `vissim.linkGroups`: signal group of every link index, space separated (required).
//! - `vissim.detector.<e1 id>`: engine detector port of a SUMO induction loop.
//! - VAP: `vissim.vap`, `vissim.pua` (files, relative to the net file) and optional
//!   `vissim.timing.<sg>` = `amber redAmber minGreen minRed` (s).
//! - RBC: `vissim.phase.<sg>` = `ring barrierGroup minGreen passage maxGreen yellow redClearance recall`
//!   (tenths of a second, recall 0/1) and `vissim.detectorGroup.<port>` = signal group it actuates.
//!
//! The loaded `<phase>`s are the fallback: when the configuration is incomplete, a detector is
//! missing or the engine rejects a step, a warning is written once and the phases run as a
//! static program from then on.
#![allow(non_snake_case)]
use crate::prelude::*;

use std::collections::{BTreeMap, BTreeSet};
use utils::common::msg_handler::write_warning;

use super::ms_simple_traffic_light_logic::{
    simple_change_step_and_duration, simple_get_current_phase_index, simple_get_index_from_offset, simple_get_offset_from_index, simple_get_phase,
    simple_get_phase_index_at_time, simple_get_phase_number, simple_get_phases, simple_load_state, simple_map_time_in_cycle,
    simple_reset_last_switch, simple_save_state, MS_SIMPLE_TRAFFIC_LIGHT_LOGIC_EXT_VT,
};
use crate::microsim::output::ms_induct_loop::{induct_loop_of, MSInductLoop};
use vissim_w74::rbc_runtime::PhaseConfig;
use vissim_w74::signal_engine::SignalEngine;
use vissim_w74::sumo_signal_adapter::{SumoLoopReading, SumoSignalAdapter, SumoSignalMap, SumoSignalSource};
use vissim_w74::vap::{parse_pua, parse_vap};
use vissim_w74::vap_runtime::{ControllerConfig, SgTiming};

pub const VISSIM_W74_VAP_PROGRAM: &str = "vissimW74Vap";
pub const VISSIM_W74_RBC_PROGRAM: &str = "vissimW74Rbc";

/// Whether `programID` selects this logic.
pub fn is_vissim_w74_program(programID: &str) -> bool {
    programID == VISSIM_W74_VAP_PROGRAM || programID == VISSIM_W74_RBC_PROGRAM
}

/// Readings of the last step, collected from SUMO induction loops.
struct LoopReadings(BTreeMap<String, SumoLoopReading>);

impl SumoSignalSource for LoopReadings {
    fn loop_readings(&self) -> BTreeMap<String, SumoLoopReading> {
        self.0.clone()
    }
    fn calls(&self) -> BTreeSet<String> {
        // shortcut: SUMO has no push-button objects, so no external calls reach the engine; add when calls are modelled
        BTreeSet::new()
    }
}

/// The last step of an induction loop as the adapter expects it (TraCI `inductionloop` lastStep* values).
fn loop_reading(l: &MSInductLoop) -> SumoLoopReading {
    let tbeg = MSNet::get_instance().get_current_time_step() - delta_t();
    let tt = steps2time(tbeg);
    let data = l.collect_vehicles_on_det(tbeg, true, true, false, false);
    SumoLoopReading {
        entered: data.iter().filter(|d| d.entryTimeM >= tt).count() as u32,
        // vehicles still on the loop carry leaveTime -1 < tt
        left: data.iter().filter(|d| d.leaveTimeM >= tt).count() as u32,
        occupied_for: l.get_occupancy_time(),
        time_since_detection: l.get_time_since_last_detection(),
        occupancy_pct: l.get_occupancy(),
        mean_speed: l.get_speed(delta_t() as i32),
        mean_length: l.get_vehicle_length(delta_t() as i32),
    }
}

/// `MSSimpleTrafficLightLogic` driven by the VISSIM VAP or RBC signal engine.
#[repr(C)]
pub struct MSVissimW74TrafficLightLogic {
    /// Base class; its phases are the fallback program
    pub base: MSSimpleTrafficLightLogic,
    /// None once the logic runs the loaded phases
    pub myAdapter: Option<SumoSignalAdapter<'static>>,
    /// Phase holding the engine's current state string
    pub myLivePhase: Box<MSPhaseDefinition>,
    /// SUMO detector ids of `myAdapter.map.detector_ports`, resolved in init
    pub myLoops: Vec<(String, Ptr<MSInductLoop>)>,
    /// The loaded phases run on their own schedule
    pub myFallbackScheduled: bool,
}

impl std::ops::Deref for MSVissimW74TrafficLightLogic {
    type Target = MSSimpleTrafficLightLogic;
    fn deref(&self) -> &MSSimpleTrafficLightLogic {
        &self.base
    }
}
impl std::ops::DerefMut for MSVissimW74TrafficLightLogic {
    fn deref_mut(&mut self) -> &mut MSSimpleTrafficLightLogic {
        &mut self.base
    }
}

fn w74(l: &MSTrafficLightLogic) -> &MSVissimW74TrafficLightLogic {
    Ptr::new(l).cast::<MSVissimW74TrafficLightLogic>().get().unwrap()
}
fn w74_try_switch(l: &mut MSTrafficLightLogic) -> SUMOTime {
    Ptr::from_mut(l).cast::<MSVissimW74TrafficLightLogic>().m().try_switch()
}
fn w74_init(l: &mut MSTrafficLightLogic, nb: &mut NLDetectorBuilder) {
    Ptr::from_mut(l).cast::<MSVissimW74TrafficLightLogic>().m().init(nb)
}
fn w74_get_current_phase_def(l: &MSTrafficLightLogic) -> &MSPhaseDefinition {
    w74(l).get_current_phase_def()
}

static MS_VISSIM_W74_TRAFFIC_LIGHT_LOGIC_VT: MSTrafficLightLogicVt = MSTrafficLightLogicVt {
    try_switch: w74_try_switch,
    get_phase_number: simple_get_phase_number,
    get_phases: simple_get_phases,
    get_phase: simple_get_phase,
    get_current_phase_index: simple_get_current_phase_index,
    get_current_phase_def: w74_get_current_phase_def,
    reset_last_switch: simple_reset_last_switch,
    get_phase_index_at_time: simple_get_phase_index_at_time,
    get_offset_from_index: simple_get_offset_from_index,
    get_index_from_offset: simple_get_index_from_offset,
    change_step_and_duration: simple_change_step_and_duration,
    add_link: MSTrafficLightLogic::add_link_base,
    init: w74_init,
    adapt_link_information_from: MSTrafficLightLogic::adapt_link_information_from_base,
    gets_major_green: MSTrafficLightLogic::gets_major_green_base,
    get_detector_states: MSTrafficLightLogic::get_detector_states_base,
    get_conditions: MSTrafficLightLogic::get_conditions_base,
    get_blocking_vehicles: MSTrafficLightLogic::get_blocking_vehicles_base,
    save_state: simple_save_state,
    load_state: simple_load_state,
    map_time_in_cycle: simple_map_time_in_cycle,
    decide_next_phase: super::ms_traffic_light_logic::default_decide_next_phase,
    can_release: super::ms_traffic_light_logic::default_can_release,
    compute_return_time: super::ms_traffic_light_logic::default_compute_return_time,
    get_min_dur: MSTrafficLightLogic::get_min_dur_base,
    get_max_dur: MSTrafficLightLogic::get_max_dur_base,
    get_earliest_end: MSTrafficLightLogic::get_earliest_end_base,
    get_latest_end: MSTrafficLightLogic::get_latest_end_base,
};

/// Whitespace separated numbers of a parameter value.
fn numbers<T: std::str::FromStr>(key: &str, value: &str) -> Result<Vec<T>, String> {
    value.split_whitespace().map(|v| v.parse().map_err(|_| format!("parameter '{key}': '{v}' is not a number"))).collect()
}

/// Engine and signal map from the `vissim.*` parameters.
fn build_adapter(programID: &str, params: &ParameterisedMap, basePath: &str) -> Result<SumoSignalAdapter<'static>, String> {
    let mut map = SumoSignalMap::default();
    map.link_groups = numbers(
        "vissim.linkGroups",
        params.get("vissim.linkGroups").ok_or("parameter 'vissim.linkGroups' is missing")?,
    )?;
    let mut detectorGroups = BTreeMap::new();
    let mut timings = BTreeMap::new();
    let mut phases = Vec::new();
    for (key, value) in params {
        let num = |s: &str| s.parse::<u32>().map_err(|_| format!("parameter '{key}': '{s}' is not a number"));
        if let Some(id) = key.strip_prefix("vissim.detector.") {
            map.detector_ports.insert(id.to_string(), num(value.trim())?);
        } else if let Some(port) = key.strip_prefix("vissim.detectorGroup.") {
            detectorGroups.insert(num(port)?, num(value.trim())?);
        } else if let Some(sg) = key.strip_prefix("vissim.timing.") {
            let t: Vec<f64> = numbers(key, value)?;
            let [amber, red_amber, min_green, min_red] = t[..] else {
                return Err(format!("parameter '{key}' needs 'amber redAmber minGreen minRed'"));
            };
            timings.insert(num(sg)?, SgTiming { amber, red_amber, min_green, min_red });
        } else if let Some(sg) = key.strip_prefix("vissim.phase.") {
            let p: Vec<u32> = numbers(key, value)?;
            let [ring, barrier_group, min_green, passage, max_green, yellow, red_clearance, recall] = p[..] else {
                return Err(format!("parameter '{key}' needs 'ring barrierGroup minGreen passage maxGreen yellow redClearance recall'"));
            };
            phases.push(PhaseConfig { sg_id: num(sg)?, ring: ring as usize, barrier_group, min_green, passage, max_green, yellow, red_clearance, recall: recall != 0 });
        }
    }
    let engine = if programID == VISSIM_W74_VAP_PROGRAM {
        let read = |key: &str| -> Result<String, String> {
            let file = params.get(key).ok_or(format!("parameter '{key}' is missing"))?;
            let path = utils::common::file_helpers::check_for_relativity(file, basePath);
            std::fs::read_to_string(&path).map_err(|e| format!("cannot read '{path}': {e}"))
        };
        // shortcut: the VAP runtime borrows its program for the engine's lifetime and the logic lives as long as the net, so the program is leaked; free it when logics are dropped
        let program = Box::leak(Box::new(parse_vap(&read("vissim.vap")?).map_err(|e| e.to_string())?));
        let pua = parse_pua(&read("vissim.pua")?).map_err(|e| e.to_string())?;
        let config = ControllerConfig { timings, detectors: map.detector_ports.values().copied().collect() };
        SignalEngine::vap(program, pua, config)
    } else {
        if phases.is_empty() {
            return Err("no 'vissim.phase.<sg>' parameter".to_string());
        }
        SignalEngine::rbc(phases, detectorGroups)
    }
    .map_err(|e| e.to_string())?;
    Ok(SumoSignalAdapter { engine, map })
}

impl MSVissimW74TrafficLightLogic {
    /// Builds the engine from the parameters; a configuration error is reported here and selects the fallback.
    /// The caller schedules the first switch: after one step (`uses_engine`) or at the loaded program's first switch.
    pub fn new(tlcontrol: &mut MSTLLogicControl, id: &str, programID: &str, offset: SUMOTime, phases: &MSTrafficLightLogic_Phases, step: i32, parameters: &ParameterisedMap, basePath: &str) -> Self {
        let mut base = MSSimpleTrafficLightLogic::new(tlcontrol, id, programID, offset, TrafficLightType::STATIC, phases, step, 0, parameters);
        base.base.vt = &MS_VISSIM_W74_TRAFFIC_LIGHT_LOGIC_VT;
        base.base.ext_vt = &MS_SIMPLE_TRAFFIC_LIGHT_LOGIC_EXT_VT;
        // until the engine's first step the links show the loaded program's current phase
        let live = Box::new(MSPhaseDefinition::new(0, base.get_current_phase_def().get_state(), ""));
        let mut this = MSVissimW74TrafficLightLogic { base, myAdapter: None, myLivePhase: live, myLoops: Vec::new(), myFallbackScheduled: false };
        match build_adapter(programID, parameters, basePath) {
            Ok(a) => this.myAdapter = Some(a),
            Err(e) => {
                // the caller schedules the loaded program as a static one
                this.myFallbackScheduled = true;
                this.warn_fallback(&e);
            }
        }
        this
    }

    /// Whether the signal engine (not the fallback program) controls the links.
    pub fn uses_engine(&self) -> bool {
        self.myAdapter.is_some()
    }

    /// The one warning written when the logic leaves the engine.
    fn warn_fallback(&self, reason: &str) {
        write_warning(&format!(
            "Traffic light '{}' program '{}': {}; running the loaded phases instead.",
            self.base.base.get_id(),
            self.base.base.get_program_id(),
            reason
        ));
    }

    /// MSTrafficLightLogic::init plus resolving and checking the configured detectors and link groups.
    pub fn init(&mut self, nb: &mut NLDetectorBuilder) {
        self.base.base.init_base(nb);
        let Some(adapter) = &self.myAdapter else { return };
        let mut problem = None;
        if adapter.map.link_groups.len() != self.base.base.myLinks.len() {
            problem = Some(format!("'vissim.linkGroups' has {} entries for {} links", adapter.map.link_groups.len(), self.base.base.myLinks.len()));
        }
        let loops = MSNet::get_instance().m().get_detector_control().get_typed_detectors(SUMO_TAG_INDUCTION_LOOP).clone();
        for id in adapter.map.detector_ports.keys() {
            match loops.get(id) {
                Some(&d) => self.myLoops.push((id.clone(), induct_loop_of(d))),
                None if problem.is_none() => problem = Some(format!("induction loop '{id}' is not known")),
                None => {}
            }
        }
        if let Some(p) = problem {
            self.myAdapter = None;
            self.warn_fallback(&p);
        }
    }

    /// One engine step per simulation step; the loaded phases once the engine is gone.
    pub fn try_switch(&mut self) -> SUMOTime {
        let now = MSNet::get_instance().get_current_time_step();
        if let Some(adapter) = &mut self.myAdapter {
            let readings = LoopReadings(self.myLoops.iter().map(|(id, l)| (id.clone(), loop_reading(l))).collect());
            match adapter.step(now, &readings) {
                Ok(state) => {
                    if state != self.myLivePhase.get_state() {
                        self.myLivePhase.set_state(&state);
                        // SwitchCommand::execute applies signals only on a phase index change, which never happens here
                        self.base.base.set_traffic_light_signals(now);
                    }
                    return delta_t();
                }
                Err(e) => {
                    self.myAdapter = None;
                    self.warn_fallback(&e.to_string());
                }
            }
        } else if self.myFallbackScheduled {
            return self.base.try_switch();
        }
        // first fallback step: show the loaded phase and finish what is left of it
        self.myFallbackScheduled = true;
        self.base.base.set_traffic_light_signals(now);
        let phase = self.base.get_current_phase_def();
        let remaining = phase.myLastSwitch + phase.duration - now;
        if remaining > 0 { remaining } else { self.base.try_switch() }
    }

    /// The engine's state while it runs, the loaded phase otherwise.
    pub fn get_current_phase_def(&self) -> &MSPhaseDefinition {
        if self.myAdapter.is_some() { &self.myLivePhase } else { self.base.get_current_phase_def() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(kv: &[(&str, &str)]) -> ParameterisedMap {
        kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn rbc_adapter_from_params() {
        let p = params(&[
            ("vissim.linkGroups", "1 1 2"),
            ("vissim.detector.det_2", "20"),
            ("vissim.detectorGroup.20", "2"),
            ("vissim.phase.1", "0 0 50 20 200 30 20 1"),
            ("vissim.phase.2", "0 0 50 20 200 30 20 0"),
        ]);
        let mut a = build_adapter(VISSIM_W74_RBC_PROGRAM, &p, "").unwrap();
        assert_eq!(a.map.link_groups, [1, 1, 2]);
        assert_eq!(a.map.detector_ports["det_2"], 20);
        // a hit on det_2 calls group 2: same sequence as sumo_signal_adapter::tests::rbc_path
        let mut hit = LoopReadings(BTreeMap::new());
        hit.0.insert("det_2".into(), SumoLoopReading { entered: 1, ..SumoLoopReading::default() });
        let idle = LoopReadings(BTreeMap::new());
        assert_eq!(a.step(1000, &hit).unwrap(), "GGr");
        for t in 2..=5 {
            assert_eq!(a.step(t * 1000, &idle).unwrap(), "GGr");
        }
        assert_eq!(a.step(6000, &idle).unwrap(), "yyr");
        assert_eq!(a.step(9000, &idle).unwrap(), "rrr");
        assert_eq!(a.step(11000, &idle).unwrap(), "rrG");
    }

    #[test]
    fn bad_params_are_errors() {
        assert_eq!(build_adapter(VISSIM_W74_RBC_PROGRAM, &params(&[]), "").err().unwrap(), "parameter 'vissim.linkGroups' is missing");
        let p = params(&[("vissim.linkGroups", "1")]);
        assert_eq!(build_adapter(VISSIM_W74_RBC_PROGRAM, &p, "").err().unwrap(), "no 'vissim.phase.<sg>' parameter");
        assert_eq!(build_adapter(VISSIM_W74_VAP_PROGRAM, &p, "").err().unwrap(), "parameter 'vissim.vap' is missing");
        let p = params(&[("vissim.linkGroups", "1"), ("vissim.phase.1", "0 0 50")]);
        assert!(build_adapter(VISSIM_W74_RBC_PROGRAM, &p, "").err().unwrap().contains("needs 'ring"));
        assert!(is_vissim_w74_program("vissimW74Vap") && is_vissim_w74_program("vissimW74Rbc") && !is_vissim_w74_program("0"));
    }
}
