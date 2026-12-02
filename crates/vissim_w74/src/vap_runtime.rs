//! Deterministic runtime for parsed VAP programs: a [`VapEnv`] that owns typed
//! signal-group states, the PUA stages/interstages and per-step detector
//! inputs, driven by [`VapRuntime::step`] (inputs -> signal displays).
//!
//! Semantics follow "VAP - Manual.pdf" (PTV Vissim 2025) chapters 3.4
//! (detectors), 3.6 (signal groups) and 3.7 (stages, interstages). Constants,
//! variables, arrays and timers live in [`Machine`]. All durations are counted
//! in controller ticks (1 / VAP_Frequency s) so `T_green(i) >= 5` style
//! comparisons are exact.

use std::collections::{BTreeMap, BTreeSet};

use crate::vap::SignalDisplay::{Amber, Green, GreenFlashing, Off, Red, RedAmber};
use crate::vap::{ArgValue, Machine, Pua, SignalDisplay, VapEnv, VapError, VapProgram};

/// Signal group attributes that Vissim (not the PUA file) defines, in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SgTiming {
    pub amber: f64,
    pub red_amber: f64,
    pub min_green: f64,
    pub min_red: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ControllerConfig {
    /// By signal group number; groups without an entry get all-zero timings.
    pub timings: BTreeMap<u32, SgTiming>,
    /// Detector port numbers the logic may query.
    pub detectors: BTreeSet<u32>,
}

/// What the simulation measured on one detector port during the last time step.
/// Ports missing from a step's inputs read as `DetectorInput::default()`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DetectorInput {
    /// Vehicle front ends detected during the step.
    pub front_ends: u32,
    pub rear_ends: u32,
    /// Seconds since the arrival of the vehicle on the detector, 0 if empty.
    pub occupancy: f64,
    /// Seconds since the detector was last occupied, 0 if occupied.
    pub headway: f64,
    pub occup_rate: f64,
    pub velocity: f64,
    pub veh_length: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StepOutput {
    /// Simulation second at the end of this controller step.
    pub time: f64,
    /// Display of every signal group, by signal group number.
    pub displays: BTreeMap<u32, SignalDisplay>,
}

#[derive(Debug, Clone)]
struct Group {
    number: u32,
    display: SignalDisplay,
    /// Last state requested by Sg_green/Sg_red/Set_sg/an interstage.
    desired: SignalDisplay,
    /// Ticks in the current display.
    display_ticks: u64,
    /// Ticks since the last change between the open (red-amber/green) and closed side.
    side_ticks: u64,
    amber: u64,
    red_amber: u64,
    min_green: u64,
    min_red: u64,
    timing: SgTiming,
}

#[derive(Debug, Clone, Default)]
struct Detector {
    input: DetectorInput,
    impulse: bool,
    /// Presence/Detection was called: clear the impulse memory after the pass.
    read: bool,
    front_ends: u32,
    rear_ends: u32,
}

#[derive(Debug, Clone, Copy)]
struct Running {
    /// Index into `Pua::interstages`.
    def: usize,
    /// Ticks since second 0 of the interstage (P_interstage may start later).
    ticks: u64,
}

fn is_open(d: SignalDisplay) -> bool {
    matches!(d, RedAmber | Green | GreenFlashing | Off)
}

fn truth(b: bool) -> f64 {
    if b { 1.0 } else { 0.0 }
}

fn num(args: &[ArgValue], k: usize) -> Result<f64, VapError> {
    match args.get(k) {
        Some(ArgValue::Num(v)) => Ok(*v),
        _ => Err(VapError::Runtime(format!(
            "parameter {} must be a number",
            k + 1
        ))),
    }
}

/// Signal group / detector numbers: integers 1..2^31-1 (manual 3.4, 3.6).
fn no(args: &[ArgValue], k: usize) -> Result<u32, VapError> {
    let v = num(args, k)?;
    if v.fract() != 0.0 || !(1.0..=2_147_483_647.0).contains(&v) {
        return Err(VapError::Runtime(format!("invalid number {v}")));
    }
    Ok(v as u32)
}

fn display(args: &[ArgValue], k: usize) -> Result<SignalDisplay, VapError> {
    match args.get(k) {
        Some(ArgValue::Display(d)) => Ok(*d),
        _ => Err(VapError::Runtime(format!(
            "parameter {} must be a signal display",
            k + 1
        ))),
    }
}

/// The Vissim side of one signal controller.
struct Controller {
    freq: u64,
    tick: u64,
    pua: Pua,
    /// In `pua.signal_groups` order (the `$IGM` row/column order).
    groups: Vec<Group>,
    detectors: BTreeMap<u32, Detector>,
    running: Vec<Running>,
    /// Tick at which each currently active stage became active.
    stage_since: BTreeMap<u32, u64>,
}

impl Controller {
    fn secs(&self, ticks: u64) -> f64 {
        ticks as f64 / self.freq as f64
    }

    /// Vissim's SimSec at the end of `tick`: exact on whole seconds, `+ 1/freq` (rounded) in between.
    // shortcut: assumes simulation resolution == VAP_Frequency (Project1: 10), pass the sim resolution if they differ.
    fn clock(&self, tick: u64) -> f64 {
        let mut t = (tick / self.freq) as f64;
        for _ in 0..tick % self.freq {
            t += 1.0 / self.freq as f64;
        }
        t
    }

    /// Seconds since a display began `ticks` ago, as Vissim gives T_green/T_red to the logic:
    /// a SimSec difference, so it can fall 1 ulp short (vap_timing_gap.md).
    fn elapsed(&self, ticks: u64) -> f64 {
        self.clock(self.tick) - self.clock(self.tick - ticks)
    }

    fn label_idx(&self, label: &str) -> usize {
        self.pua
            .signal_groups
            .iter()
            .position(|g| g.label == label)
            .expect("parse_pua validates signal group labels")
    }

    fn sg(&self, args: &[ArgValue]) -> Result<usize, VapError> {
        let n = no(args, 0)?;
        self.groups
            .iter()
            .position(|g| g.number == n)
            .ok_or_else(|| VapError::Runtime(format!("signal group {n} is not defined")))
    }

    fn det(&mut self, args: &[ArgValue]) -> Result<&mut Detector, VapError> {
        let n = no(args, 0)?;
        self.detectors
            .get_mut(&n)
            .ok_or_else(|| VapError::Runtime(format!("detector port {n} is not defined")))
    }

    // ------------------------------------------------------------ signal groups

    fn set_display(&mut self, i: usize, d: SignalDisplay) {
        let g = &mut self.groups[i];
        if is_open(d) != is_open(g.display) {
            g.side_ticks = 0;
        }
        g.display = d;
        g.display_ticks = 0;
    }

    /// Start green, red-amber first if the group has one.
    fn open(&mut self, i: usize) {
        self.groups[i].desired = Green;
        if !is_open(self.groups[i].display) {
            let d = if self.groups[i].red_amber > 0 {
                RedAmber
            } else {
                Green
            };
            self.set_display(i, d);
        }
    }

    /// End green, amber first if the group has one.
    fn close(&mut self, i: usize) {
        self.groups[i].desired = Red;
        if is_open(self.groups[i].display) {
            let d = if self.groups[i].amber > 0 { Amber } else { Red };
            self.set_display(i, d);
        }
    }

    /// Carry out a pending Green/Red request once the minimum display time is over.
    fn settle(&mut self, i: usize) {
        let g = &self.groups[i];
        if g.desired == Green && g.display == Red && g.display_ticks >= g.min_red {
            self.open(i);
        } else if g.desired == Red && g.display == Green && g.display_ticks >= g.min_green {
            self.close(i);
        }
    }

    fn request(&mut self, i: usize, d: SignalDisplay) {
        match d {
            Green | Red => {
                self.groups[i].desired = d;
                self.settle(i);
            }
            // shortcut: Set_sg to flashing/off displays switches directly (no Vissim transition table), add transitions if a logic needs them.
            _ => {
                self.groups[i].desired = d;
                if self.groups[i].display != d {
                    self.set_display(i, d);
                }
            }
        }
    }

    /// Manual 3.6: seconds until group `i` may show red-amber/green. Conflicting
    /// open groups count their full intergreen, closed ones the rest of it.
    /// Vissim 2025 times the part after the amber from the red start on SimSec
    /// (vap_timing_gap.md: 130/130 intergreen ends in 5 runs), the amber itself in whole ticks.
    fn remaining_intergreen(&self, i: usize) -> f64 {
        let Some(m) = &self.pua.intergreen else {
            return 0.0;
        };
        let mut rest = 0.0f64;
        for (j, row) in m.iter().enumerate() {
            let ig = row[i];
            if j == i || ig == -127 {
                continue;
            }
            let h = &self.groups[j];
            let mut r = ig as f64 - self.secs(self.groups[i].red_amber);
            if !is_open(h.display) {
                r = r - self.secs(h.side_ticks - h.display_ticks) - self.elapsed(h.display_ticks);
            }
            rest = rest.max(r);
        }
        rest
    }

    // ------------------------------------------------------------ stages

    fn stage_active(&self, no: u32) -> bool {
        let Some(st) = self.pua.stages.iter().find(|s| s.number == no) else {
            return false;
        };
        let shows =
            |l: &String, ok: &[SignalDisplay]| ok.contains(&self.groups[self.label_idx(l)].display);
        st.green.iter().all(|l| shows(l, &[RedAmber, Green]))
            && st.red.iter().all(|l| shows(l, &[Amber, Red]))
            && !self.running.iter().any(|r| {
                let d = &self.pua.interstages[r.def];
                d.from_stage == no || d.to_stage == no
            })
    }

    fn refresh_stages(&mut self) {
        let tick = self.tick;
        for k in 0..self.pua.stages.len() {
            let no = self.pua.stages[k].number;
            if self.stage_active(no) {
                self.stage_since.entry(no).or_insert(tick);
            } else {
                self.stage_since.remove(&no);
            }
        }
    }

    // ------------------------------------------------------------ interstages

    /// Apply the transitions of running interstage `k` that fall on its current second.
    fn fire(&mut self, k: usize) {
        let Running { def, ticks } = self.running[k];
        if ticks % self.freq != 0 {
            return;
        }
        let s = (ticks / self.freq) as i64;
        for t in 0..self.pua.interstages[def].transitions.len() {
            let tr = &self.pua.interstages[def].transitions[t];
            let (i, red_end, green_end) = (
                self.label_idx(&tr.signal_group),
                tr.red_end as i64,
                tr.green_end as i64,
            );
            // -127 / 127 mean minus / plus infinity.
            if red_end.abs() != 127 && red_end == s {
                self.open(i);
            }
            if green_end.abs() != 127 && green_end == s {
                self.close(i);
            }
        }
    }

    fn finished(&self, k: usize) -> bool {
        let r = self.running[k];
        r.ticks >= self.pua.interstages[r.def].length as u64 * self.freq
    }

    fn start_interstage(&mut self, def: usize, start_sec: u64) {
        self.running.retain(|r| r.def != def);
        self.running.push(Running {
            def,
            ticks: start_sec * self.freq,
        });
        let k = self.running.len() - 1;
        self.fire(k);
        if self.finished(k) {
            self.running.remove(k);
        }
    }

    fn running_ticks(&self, def: Option<usize>) -> Option<u64> {
        let def = def?;
        self.running.iter().find(|r| r.def == def).map(|r| r.ticks)
    }

    fn full_def(&self, from: f64, to: f64) -> Option<usize> {
        self.pua
            .interstages
            .iter()
            .position(|d| d.from_stage as f64 == from && d.to_stage as f64 == to)
    }

    fn partial_def(&self, n: f64) -> Option<usize> {
        self.pua
            .interstages
            .iter()
            .position(|d| d.number.is_some_and(|x| x as f64 == n))
    }

    // ------------------------------------------------------------ time step

    /// Advance the controller clock by one tick before the logic runs.
    fn advance(&mut self, inputs: &BTreeMap<u32, DetectorInput>) -> Result<(), VapError> {
        self.tick += 1;
        // The starting displays begin at the first call, which sees them at 0 ticks: VISSIM 2025
        // signals-on traces (seeds 1-3) end the first 2+6 min green at 8.1 s, not 8.0 s.
        let first = self.tick == 1;
        for g in &mut self.groups {
            if !first {
                g.display_ticks += 1;
                g.side_ticks += 1;
            }
            let next = match g.display {
                Amber if g.display_ticks >= g.amber => Some(Red),
                RedAmber if g.display_ticks >= g.red_amber => Some(Green),
                _ => None,
            };
            if let Some(d) = next {
                g.display = d; // same side: side_ticks keeps counting
                g.display_ticks = 0;
            }
        }
        for i in 0..self.groups.len() {
            self.settle(i);
        }
        for r in &mut self.running {
            r.ticks += 1;
        }
        let mut k = 0;
        while k < self.running.len() {
            self.fire(k);
            if self.finished(k) {
                self.running.remove(k);
            } else {
                k += 1;
            }
        }
        self.refresh_stages();

        if let Some(p) = inputs.keys().find(|p| !self.detectors.contains_key(*p)) {
            return Err(VapError::Runtime(format!(
                "detector port {p} is not defined"
            )));
        }
        for (port, d) in &mut self.detectors {
            d.input = inputs.get(port).copied().unwrap_or_default();
            d.impulse |= d.input.front_ends > 0;
            d.front_ends += d.input.front_ends;
            d.rear_ends += d.input.rear_ends;
        }
        Ok(())
    }

    fn after_pass(&mut self) {
        for d in self.detectors.values_mut() {
            if d.read {
                d.impulse = false;
                d.read = false;
            }
        }
    }
}

impl VapEnv for Controller {
    fn call(&mut self, func: &'static str, args: &[ArgValue]) -> Result<f64, VapError> {
        Ok(match func {
            // ---- detectors (manual 3.4)
            "presence" | "detection" => {
                let d = self.det(args)?;
                d.read = true;
                truth(d.impulse || (func == "detection" && d.input.occupancy > 0.0))
            }
            "occupancy" => self.det(args)?.input.occupancy,
            "occupancy10" => self.det(args)?.input.occupancy * 10.0,
            "occup_rate" => self.det(args)?.input.occup_rate,
            // VISSIM 2025 traces: gaps of 3.001 s and 3.002 s do not pass `Headway10 > 30`, 3.013 s does,
            // so the logic sees the gap in 1/100 s (vap_timing_gap.md; truncation fits the traces equally).
            "headway" => (self.det(args)?.input.headway * 100.0).round() / 100.0,
            "headway10" => (self.det(args)?.input.headway * 100.0).round() / 10.0,
            "velocity" => self.det(args)?.input.velocity,
            "veh_length" => self.det(args)?.input.veh_length,
            "front_ends" => self.det(args)?.front_ends as f64,
            "rear_ends" => self.det(args)?.rear_ends as f64,
            "clear_front_ends" => {
                self.det(args)?.front_ends = 0;
                0.0
            }
            "clear_rear_ends" => {
                self.det(args)?.rear_ends = 0;
                0.0
            }

            // ---- signal groups (manual 3.6)
            "current_state" => truth(self.groups[self.sg(args)?].display == display(args, 1)?),
            "desired_state" => truth(self.groups[self.sg(args)?].desired == display(args, 1)?),
            "sg_green" => {
                let i = self.sg(args)?;
                self.request(i, Green);
                0.0
            }
            "sg_red" => {
                let i = self.sg(args)?;
                self.request(i, Red);
                0.0
            }
            "set_sg" => {
                let i = self.sg(args)?;
                self.request(i, display(args, 1)?);
                0.0
            }
            "set_sg_direct" => {
                let (i, d) = (self.sg(args)?, display(args, 1)?);
                self.groups[i].desired = d;
                self.set_display(i, d);
                0.0
            }
            "t_green" | "t_red" | "t_free" | "t_stop" => {
                let g = &self.groups[self.sg(args)?];
                let (shown, t) = match func {
                    "t_green" => (g.display == Green, g.display_ticks),
                    "t_red" => (g.display == Red, g.display_ticks),
                    "t_free" => (matches!(g.display, RedAmber | Green), g.side_ticks),
                    _ => (matches!(g.display, Amber | Red), g.side_ticks),
                };
                if shown { self.elapsed(t) } else { 0.0 }
            }
            "t_green_min" => self.groups[self.sg(args)?].timing.min_green,
            "t_red_min" => self.groups[self.sg(args)?].timing.min_red,
            "remaining_intergreen" => {
                let i = self.sg(args)?;
                self.remaining_intergreen(i)
            }
            "test_intergreen" => {
                let i = self.sg(args)?;
                truth(self.remaining_intergreen(i) == 0.0)
            }
            "intergreen" => {
                let i = self.sg(args)?;
                let j = self.sg(&args[1..])?;
                match &self.pua.intergreen {
                    Some(m) => m[i][j] as f64,
                    None => 0.0,
                }
            }

            // ---- stages and interstages (manual 3.7); unknown stages read as 0
            "stage_active" => truth(self.stage_active(num(args, 0)? as u32)),
            "stage_duration" => {
                let s = num(args, 0)? as u32;
                match self.stage_since.get(&s) {
                    Some(&t) if self.stage_active(s) => self.secs(self.tick - t),
                    _ => 0.0,
                }
            }
            "any_interstage_active" => truth(!self.running.is_empty()),
            "interstage" => {
                let (from, to) = (num(args, 0)?, num(args, 1)?);
                let Some(def) = self.full_def(from, to) else {
                    return Err(VapError::Runtime(format!(
                        "interstage ({from}, {to}) is not defined in the PUA file"
                    )));
                };
                if !self.stage_active(from as u32) {
                    return Err(VapError::Runtime(format!(
                        "interstage ({from}, {to}): stage {from} is not running"
                    )));
                }
                self.start_interstage(def, 0);
                0.0
            }
            "interstage_active" => {
                let def = self.full_def(num(args, 0)?, num(args, 1)?);
                truth(self.running_ticks(def).is_some())
            }
            "interstage_duration" => {
                let def = self.full_def(num(args, 0)?, num(args, 1)?);
                self.running_ticks(def).map_or(0.0, |t| self.secs(t))
            }
            "interstage_length" => self
                .full_def(num(args, 0)?, num(args, 1)?)
                .map_or(0.0, |d| self.pua.interstages[d].length as f64),
            "p_interstage" => {
                let n = num(args, 0)?;
                let sec = num(args, 1)?;
                let Some(def) = self.partial_def(n) else {
                    return Err(VapError::Runtime(format!(
                        "partial interstage {n} is not defined in the PUA file"
                    )));
                };
                // shortcut: fractional start seconds are truncated; the manual only shows whole seconds.
                self.start_interstage(def, sec.max(0.0) as u64);
                0.0
            }
            "p_interstage_active" => {
                let def = self.partial_def(num(args, 0)?);
                truth(self.running_ticks(def).is_some())
            }
            "p_interstage_duration" => {
                let def = self.partial_def(num(args, 0)?);
                self.running_ticks(def).map_or(0.0, |t| self.secs(t))
            }
            "p_interstage_length" => self
                .partial_def(num(args, 0)?)
                .map_or(0.0, |d| self.pua.interstages[d].length as f64),

            // shortcut: PT telegrams, V2I, markers, parameters, frames, cycle time and
            // program/route/speed commands need simulation data this runtime has no inputs for.
            _ => {
                return Err(VapError::Runtime(format!(
                    "{func} is not supported by the VAP runtime"
                )));
            }
        })
    }
}

/// A VAP program bound to its PUA file and Vissim signal group timings.
pub struct VapRuntime<'p> {
    machine: Machine<'p>,
    ctrl: Controller,
}

impl<'p> VapRuntime<'p> {
    /// Groups of the first `$STARTING_STAGE`s show green, all others red.
    // Starting displays have no pre-start history: min red / intergreen count from the first call (see advance).
    pub fn new(
        program: &'p VapProgram,
        pua: Pua,
        config: ControllerConfig,
    ) -> Result<Self, VapError> {
        let machine = Machine::new(program, Some(&pua))?;
        let freq = program.frequency.max(1) as u64;
        let green: BTreeSet<&str> = pua
            .stages
            .iter()
            .filter(|s| pua.starting_stages.contains(&s.number))
            .flat_map(|s| s.green.iter().map(String::as_str))
            .collect();
        let tk = |s: f64| (s * freq as f64).round() as u64;
        let groups = pua
            .signal_groups
            .iter()
            .map(|g| {
                let timing = config.timings.get(&g.number).copied().unwrap_or_default();
                let d = if green.contains(g.label.as_str()) {
                    Green
                } else {
                    Red
                };
                Group {
                    number: g.number,
                    display: d,
                    desired: d,
                    display_ticks: 0,
                    side_ticks: 0,
                    amber: tk(timing.amber),
                    red_amber: tk(timing.red_amber),
                    min_green: tk(timing.min_green),
                    min_red: tk(timing.min_red),
                    timing,
                }
            })
            .collect();
        let mut ctrl = Controller {
            freq,
            tick: 0,
            pua,
            groups,
            detectors: config
                .detectors
                .iter()
                .map(|&p| (p, Detector::default()))
                .collect(),
            running: Vec::new(),
            stage_since: BTreeMap::new(),
        };
        ctrl.refresh_stages();
        Ok(VapRuntime { machine, ctrl })
    }

    /// One controller time step (1 / VAP_Frequency s): advance signal
    /// transitions, interstages and detectors, run the logic once, and
    /// return the resulting displays.
    pub fn step(&mut self, inputs: &BTreeMap<u32, DetectorInput>) -> Result<StepOutput, VapError> {
        self.ctrl.advance(inputs)?;
        self.machine.step(&mut self.ctrl)?;
        self.ctrl.after_pass();
        Ok(StepOutput {
            time: self.ctrl.secs(self.ctrl.tick),
            displays: self
                .ctrl
                .groups
                .iter()
                .map(|g| (g.number, g.display))
                .collect(),
        })
    }

    /// Variables, arrays and timers of the running logic.
    pub fn machine(&self) -> &Machine<'p> {
        &self.machine
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vap::{parse_pua, parse_vap};

    /// The Proj1 fixtures kept verbatim in vap.rs (its `fixtures` module is private).
    fn fixture(name: &str) -> &'static str {
        let src = include_str!("vap.rs");
        let head = format!("pub const {name}: &str = r##\"");
        let body = &src[src.find(&head).expect("fixture in vap.rs") + head.len()..];
        &body[..body.find("\"##").expect("fixture end")]
    }

    const MANUAL_PUA: &str = "$SIGNAL_GROUPS\n$\n K1 1\n K2 2\n$STAGES\n$\nstage_1 K1\nred K2\nstage_2 K2\nred K1\n\
        $STARTING_STAGE\n$\nstage_1\n\
        $INTERSTAGE ----\nlength [s]  : 3\nfrom stage : 1\nto stage : 2\n$- - -\n K1 -127 0\n K2 3 127\n\
        $INTERSTAGE ----\nInterstage_number : 12\nlength : 10\nfrom stage : 2\nto stage : 1\n$- - -\n K1 5 127\n K2 -127 0\n\
        $END\n";

    #[test]
    fn sample_program_runs_actuated_phases() {
        let p = parse_vap(fixture("PROJ1_VAP")).unwrap();
        let pua = parse_pua(fixture("PROJ1_PUA")).unwrap();
        let ports = [11, 21, 31, 41, 51, 61, 71, 81];
        let timing = SgTiming {
            amber: 3.0,
            red_amber: 0.0,
            min_green: 5.0,
            min_red: 0.0,
        };
        let config = ControllerConfig {
            timings: (1..=8).map(|n| (n, timing)).collect(),
            detectors: ports.into_iter().collect(),
        };
        // Empty approaches: no calls except recall on 4 and 8, every gap long enough to gap out.
        let inputs: BTreeMap<u32, DetectorInput> = ports
            .iter()
            .map(|&p| {
                let d = DetectorInput {
                    headway: 10.0,
                    ..DetectorInput::default()
                };
                (p, d)
            })
            .collect();
        let run = || -> Vec<StepOutput> {
            let mut rt = VapRuntime::new(&p, pua.clone(), config.clone()).unwrap();
            (0..200).map(|_| rt.step(&inputs).unwrap()).collect()
        };
        let out = run();
        let at = |tick: usize, sg: u32| out[tick - 1].displays[&sg];

        assert_eq!(out[0].time, 0.1);
        // Starting stages 2 and 6 hold green until min green (5 s, counted from the first call), then gap out together.
        assert_eq!((at(1, 2), at(1, 6), at(1, 4)), (Green, Green, Red));
        assert_eq!(at(50, 2), Green);
        assert_eq!((at(51, 2), at(51, 6)), (Amber, Amber));
        assert_eq!(at(80, 2), Amber);
        assert_eq!((at(81, 2), at(81, 6)), (Red, Red));
        // Intergreen 2->4 is 5 s after green end (tick 101), then the 4 s LPI timer runs.
        assert_eq!(at(140, 4), Red);
        assert_eq!(at(141, 4), Green);
        // 8 shares the LPI timer, which 4 reset at tick 141: another 4 s.
        assert_eq!(at(180, 8), Red);
        assert_eq!(at(181, 8), Green);
        assert_eq!((at(200, 4), at(200, 2), at(200, 1)), (Green, Red, Red));
        // Deterministic: same inputs, same outputs.
        assert_eq!(run(), out);
    }

    /// Proj1 with empty detectors against VISSIM 2025 (zero-demand Project1, `sigon_seed9_sg.csv`):
    /// the late 2+6 greens (582, 2904), min green (663) and 4 green (3075) come from SimSec timing.
    #[test]
    fn idle_proj1_matches_vissim_trace() {
        let p = parse_vap(fixture("PROJ1_VAP")).unwrap();
        let pua = parse_pua(fixture("PROJ1_PUA")).unwrap();
        let ports = [11, 21, 31, 41, 51, 61, 71, 81];
        let config = ControllerConfig {
            timings: (1..=8)
                .map(|n| {
                    let (amber, min_green) = if n % 2 == 0 { (3.5, 8.0) } else { (3.0, 6.0) };
                    (n, SgTiming { amber, min_green, ..SgTiming::default() })
                })
                .collect(),
            detectors: ports.into_iter().collect(),
        };
        let mut rt = VapRuntime::new(&p, pua, config).unwrap();
        let mut seen = Vec::new();
        let mut last = BTreeMap::new();
        for n in 1..=3300u32 {
            let inputs = ports
                .iter()
                .map(|&q| (q, DetectorInput { headway: n as f64 / 10.0, ..DetectorInput::default() }))
                .collect();
            let out = rt.step(&inputs).unwrap();
            for sg in [2, 4, 8] {
                let d = out.displays[&sg];
                if last.insert(sg, d).is_some_and(|p| p != d) {
                    seen.push((n, sg, d));
                }
            }
        }
        let vissim = [
            (81, 2, Amber), (116, 2, Red), (171, 4, Green), (211, 8, Green), (531, 4, Amber), (531, 8, Amber),
            (566, 4, Red), (566, 8, Red), (582, 2, Green), (663, 2, Amber), (698, 2, Red), (753, 4, Green),
            (793, 8, Green), (1113, 4, Amber), (1113, 8, Amber), (1148, 4, Red), (1148, 8, Red), (1163, 2, Green),
            (1243, 2, Amber), (1278, 2, Red), (1333, 4, Green), (1373, 8, Green), (1693, 4, Amber), (1693, 8, Amber),
            (1728, 4, Red), (1728, 8, Red), (1743, 2, Green), (1823, 2, Amber), (1858, 2, Red), (1913, 4, Green),
            (1953, 8, Green), (2273, 4, Amber), (2273, 8, Amber), (2308, 4, Red), (2308, 8, Red), (2323, 2, Green),
            (2403, 2, Amber), (2438, 2, Red), (2493, 4, Green), (2533, 8, Green), (2853, 4, Amber), (2853, 8, Amber),
            (2888, 4, Red), (2888, 8, Red), (2904, 2, Green), (2984, 2, Amber), (3019, 2, Red), (3075, 4, Green),
            (3115, 8, Green),
        ];
        assert_eq!(seen, vissim);
    }

    #[test]
    fn interstage_switches_stages() {
        let pua = parse_pua(MANUAL_PUA).unwrap();
        let p = parse_vap(
            "PROGRAM p; ia := Interstage_active(1, 2); \
             IF Stage_active(1) AND (Stage_duration(1) >= 2) THEN Interstage(1, 2) END; \
             sd := Stage_duration(2).",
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
        let mut rt = VapRuntime::new(&p, pua, config).unwrap();
        let none = BTreeMap::new();
        let expected = [
            (Green, Red, 0.0),
            (Amber, Red, 0.0), // interstage starts: K1 green end at second 0
            (Amber, Red, 1.0),
            (Red, Red, 1.0),
            (Red, RedAmber, 0.0), // K2 red end at second 3, interstage over
            (Red, Green, 0.0),
        ];
        for (k, (k1, k2, ia)) in expected.into_iter().enumerate() {
            let out = rt.step(&none).unwrap();
            assert_eq!(out.time, (k + 1) as f64);
            assert_eq!(
                (out.displays[&1], out.displays[&2]),
                (k1, k2),
                "step {}",
                k + 1
            );
            assert_eq!(rt.machine().var("ia"), ia, "step {}", k + 1);
        }
        assert_eq!(rt.machine().var("sd"), 1.0);
    }

    #[test]
    fn detectors_partial_interstages_and_errors() {
        let pua = parse_pua(MANUAL_PUA).unwrap();
        let config = ControllerConfig {
            detectors: [5].into_iter().collect(),
            ..ControllerConfig::default()
        };
        let p = parse_vap(
            "PROGRAM p; a := Presence(5); b := Front_ends(5); \
             IF NOT done THEN P_interstage(12, 4); done := 1 END; d := P_interstage_duration(12).",
        )
        .unwrap();
        let mut rt = VapRuntime::new(&p, pua.clone(), config.clone()).unwrap();
        let hit: BTreeMap<u32, DetectorInput> = [(
            5,
            DetectorInput {
                front_ends: 1,
                ..DetectorInput::default()
            },
        )]
        .into_iter()
        .collect();
        rt.step(&hit).unwrap();
        let m = rt.machine();
        assert_eq!((m.var("a"), m.var("b"), m.var("d")), (1.0, 1.0, 4.0));
        // Impulse memory is cleared after Presence was read; the counter stays.
        let out = rt.step(&BTreeMap::new()).unwrap();
        let m = rt.machine();
        assert_eq!((m.var("a"), m.var("b"), m.var("d")), (0.0, 1.0, 5.0));
        // Partial interstage 12: K1 red end at second 5 (already green), K2 stays red.
        assert_eq!((out.displays[&1], out.displays[&2]), (Green, Red));
        for _ in 0..5 {
            rt.step(&BTreeMap::new()).unwrap();
        }
        assert_eq!(rt.machine().var("d"), 0.0); // ended after second 10

        // Gap values from VISSIM seed 2 (67.2 s, 224.4 s) and seed 1 (43.5 s): only 3.013 s gaps out.
        let p = parse_vap("PROGRAM p; a := Headway10(5) > 30; h := Headway(5).").unwrap();
        for (gap, out, h) in [(3.0009898677, 0.0, 3.0), (3.0020427151, 0.0, 3.0), (3.013, 1.0, 3.01)] {
            let mut rt = VapRuntime::new(&p, pua.clone(), config.clone()).unwrap();
            let d = DetectorInput { headway: gap, ..DetectorInput::default() };
            rt.step(&[(5, d)].into_iter().collect()).unwrap();
            assert_eq!((rt.machine().var("a"), rt.machine().var("h")), (out, h), "gap {gap}");
        }

        let err = |src: &str| {
            let p = parse_vap(src).unwrap();
            let mut rt = VapRuntime::new(&p, pua.clone(), config.clone()).unwrap();
            rt.step(&BTreeMap::new()).unwrap_err()
        };
        assert!(matches!(
            err("PROGRAM p; Interstage(1, 3)."),
            VapError::Runtime(_)
        ));
        assert!(matches!(
            err("PROGRAM p; Interstage(2, 1)."),
            VapError::Runtime(_)
        ));
        assert!(matches!(
            err("PROGRAM p; x := Presence(9)."),
            VapError::Runtime(_)
        ));
        assert!(matches!(
            err("PROGRAM p; Sg_green(3)."),
            VapError::Runtime(_)
        ));
        assert!(matches!(
            err("PROGRAM p; x := Cycle_second."),
            VapError::Runtime(_)
        ));
    }
}
