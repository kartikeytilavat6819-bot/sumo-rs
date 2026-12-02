//! RBCController.dll ring-barrier runtime loop: ring/barrier timing -> signal-group outputs.
//!
//! Proven from the RBC2025 decompile:
//! - `FUN_180014e30` (SC_DLL_Calculate): runs the controller step (vtable +0x48), then for every
//!   output record `{sg_id, _, color}` maps color 0 -> 2, 1 -> 1, 2|3 -> 8, other -> 4 and writes it
//!   with `FUN_18001d590(state, sg_id, 0)` = [`set_signal_group_state`] with flag `false`.
//! - Time is integer tenths of a second (`(double)t / 10.0` into +0x70/+0x68; `*10 /` in `FUN_180016010`).
//! - `FUN_180016010` reports per-ring values for exactly 4 rings.
//!
//! shortcut: the step itself sits behind virtual dispatch (vtable +0x48) and is not localized; the
//! timing rules here are standard NEMA actuated ring-barrier logic (min green, passage gap-out,
//! max-out from green start, yellow, red clearance, rings cross barriers together), not decompiled.
//! Upgrade once the controller vtable is recovered.

use crate::rbc_controller::{RbcError, RbcSignalGroup, set_signal_group_state};

/// Rings reported by `FUN_180016010` (loop `0..=3`).
pub const MAX_RINGS: usize = 4;

/// One phase / signal group. All times in tenths of a second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhaseConfig {
    pub sg_id: u32,
    pub ring: usize,
    pub barrier_group: u32,
    pub min_green: u32,
    pub passage: u32,
    pub max_green: u32,
    pub yellow: u32,
    pub red_clearance: u32,
    /// Minimum recall: the phase is called whenever it is not green.
    pub recall: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interval {
    Red,
    Green,
    Yellow,
    RedClearance,
}

impl Interval {
    /// Output color code consumed by SC_DLL_Calculate's switch.
    /// shortcut: which code is which color is UNPROVEN; the two reds share the proven `2|3` arm.
    pub fn color_code(self) -> u32 {
        match self {
            Interval::Green => 0,
            Interval::Yellow => 1,
            Interval::Red => 2,
            Interval::RedClearance => 3,
        }
    }
}

/// The color switch in `FUN_180014e30`.
pub fn color_to_vissim_state(color: u32) -> i32 {
    match color {
        0 => 2,
        1 => 1,
        2 | 3 => 8,
        _ => 4,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeError {
    RingOutOfRange { sg_id: u32, ring: usize },
    DuplicateSignalGroup(u32),
    Rbc(RbcError),
}

/// Inputs of one controller step.
#[derive(Clone, Copy, Debug)]
pub struct StepInputs<'a> {
    /// Step length in tenths of a second.
    pub dt: u32,
    /// Signal groups whose detectors report presence during this step.
    pub actuated: &'a [u32],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SignalGroupOutput {
    pub sg_id: u32,
    pub interval: Interval,
    pub color: u32,
    pub vissim_state: i32,
    /// RBC-internal state after the `FUN_18001d590` write.
    pub rbc_state: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RingState {
    /// Position in the ring sequence of the phase timing / last served in this barrier pass.
    pos: Option<usize>,
    /// `Red` = idle (no phase timing).
    interval: Interval,
    elapsed: u32,
    gap: u32,
}

const IDLE: RingState = RingState {
    pos: None,
    interval: Interval::Red,
    elapsed: 0,
    gap: 0,
};

#[derive(Clone, Debug)]
pub struct RbcRuntime {
    phases: Vec<PhaseConfig>,
    /// Phase indices per ring, in configuration order.
    seqs: [Vec<usize>; MAX_RINGS],
    /// Barrier groups, sorted ascending; served cyclically.
    barriers: Vec<u32>,
    barrier: usize,
    rings: [RingState; MAX_RINGS],
    calls: Vec<bool>,
    groups: Vec<RbcSignalGroup>,
    time: u64,
}

impl RbcRuntime {
    pub fn new(phases: Vec<PhaseConfig>) -> Result<Self, RuntimeError> {
        let mut seqs: [Vec<usize>; MAX_RINGS] = Default::default();
        for (i, p) in phases.iter().enumerate() {
            if p.ring >= MAX_RINGS {
                return Err(RuntimeError::RingOutOfRange {
                    sg_id: p.sg_id,
                    ring: p.ring,
                });
            }
            if phases[..i].iter().any(|q| q.sg_id == p.sg_id) {
                return Err(RuntimeError::DuplicateSignalGroup(p.sg_id));
            }
            seqs[p.ring].push(i);
        }
        let mut barriers: Vec<u32> = phases.iter().map(|p| p.barrier_group).collect();
        barriers.sort_unstable();
        barriers.dedup();
        let groups = phases
            .iter()
            .map(|p| RbcSignalGroup {
                id: p.sg_id,
                state: 0,
                flag: false,
            })
            .collect();
        Ok(Self {
            calls: vec![false; phases.len()],
            phases,
            seqs,
            barriers,
            barrier: 0,
            rings: [IDLE; MAX_RINGS],
            groups,
            time: 0,
        })
    }

    /// Controller time in tenths of a second.
    pub fn time(&self) -> u64 {
        self.time
    }

    pub fn groups(&self) -> &[RbcSignalGroup] {
        &self.groups
    }

    /// Interval currently shown by phase `i`.
    fn interval_of(&self, i: usize) -> Interval {
        let r = self.rings[self.phases[i].ring];
        match r.pos {
            Some(k) if self.seqs[self.phases[i].ring][k] == i => r.interval,
            _ => Interval::Red,
        }
    }

    /// Next called phase position in ring `r` within the current barrier group.
    fn next_in_barrier(&self, r: usize) -> Option<usize> {
        let b = *self.barriers.get(self.barrier)?;
        let start = self.rings[r].pos.map_or(0, |k| k + 1);
        (start..self.seqs[r].len()).find(|&k| {
            let i = self.seqs[r][k];
            self.phases[i].barrier_group == b && self.calls[i]
        })
    }

    fn start_called_phases(&mut self) {
        for r in 0..MAX_RINGS {
            if self.rings[r].interval != Interval::Red {
                continue;
            }
            if let Some(k) = self.next_in_barrier(r) {
                self.rings[r] = RingState {
                    pos: Some(k),
                    interval: Interval::Green,
                    elapsed: 0,
                    gap: 0,
                };
                self.calls[self.seqs[r][k]] = false;
            }
        }
    }

    /// Advance by one step and return every signal group's output, in configuration order.
    pub fn step(&mut self, inputs: &StepInputs) -> Result<Vec<SignalGroupOutput>, RuntimeError> {
        self.time += u64::from(inputs.dt);
        for r in &mut self.rings {
            if r.interval != Interval::Red {
                r.elapsed += inputs.dt;
                r.gap += inputs.dt;
            }
        }

        // Detectors extend a green phase; otherwise detectors and recalls place a call.
        for i in 0..self.phases.len() {
            let p = self.phases[i];
            let detected = inputs.actuated.contains(&p.sg_id);
            if self.interval_of(i) == Interval::Green {
                if detected {
                    self.rings[p.ring].gap = 0;
                }
            } else if detected || p.recall {
                self.calls[i] = true;
            }
        }

        let any_call = self.calls.contains(&true);
        for r in 0..MAX_RINGS {
            let Some(k) = self.rings[r].pos else { continue };
            let p = self.phases[self.seqs[r][k]];
            let s = &mut self.rings[r];
            // Without a conflicting call the phase rests in green.
            if s.interval == Interval::Green
                && s.elapsed >= p.min_green
                && (s.gap >= p.passage || s.elapsed >= p.max_green)
                && any_call
            {
                s.interval = Interval::Yellow;
                s.elapsed = 0;
            }
            if s.interval == Interval::Yellow && s.elapsed >= p.yellow {
                s.interval = Interval::RedClearance;
                s.elapsed = 0;
            }
            if s.interval == Interval::RedClearance && s.elapsed >= p.red_clearance {
                s.interval = Interval::Red;
                s.elapsed = 0;
            }
        }

        self.start_called_phases();
        // All rings idle at the barrier: cross to the next barrier group holding a call.
        if self.rings.iter().all(|r| r.interval == Interval::Red) && self.calls.contains(&true) {
            let n = self.barriers.len();
            let target = (1..=n).map(|d| (self.barrier + d) % n).find(|&b| {
                (0..self.phases.len())
                    .any(|i| self.calls[i] && self.phases[i].barrier_group == self.barriers[b])
            });
            if let Some(b) = target {
                self.barrier = b;
                for r in &mut self.rings {
                    r.pos = None;
                }
                self.start_called_phases();
            }
        }

        let mut out = Vec::with_capacity(self.phases.len());
        for i in 0..self.phases.len() {
            let sg_id = self.phases[i].sg_id;
            let interval = self.interval_of(i);
            let color = interval.color_code();
            let vissim_state = color_to_vissim_state(color);
            set_signal_group_state(&mut self.groups, sg_id, vissim_state, false)
                .map_err(RuntimeError::Rbc)?;
            out.push(SignalGroupOutput {
                sg_id,
                interval,
                color,
                vissim_state,
                rbc_state: self.groups[i].state,
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn interval(out: &[SignalGroupOutput], sg: u32) -> Interval {
        out.iter().find(|o| o.sg_id == sg).unwrap().interval
    }

    /// Runs `steps` one-second steps; `act(step)` gives the actuated groups (steps are 1-based).
    fn run(
        rt: &mut RbcRuntime,
        steps: usize,
        act: impl Fn(usize) -> Vec<u32>,
    ) -> Vec<Vec<SignalGroupOutput>> {
        (1..=steps)
            .map(|s| {
                let a = act(s);
                rt.step(&StepInputs {
                    dt: 10,
                    actuated: &a,
                })
                .unwrap()
            })
            .collect()
    }

    #[test]
    fn color_chain_matches_decompile() {
        // interval -> color -> VISSIM code (FUN_180014e30) -> RBC state (FUN_18001d590)
        let expect = [
            (Interval::Green, 0, 2, 0),
            (Interval::Yellow, 1, 1, 2),
            (Interval::Red, 2, 8, 3),
            (Interval::RedClearance, 3, 8, 3),
        ];
        for (iv, color, vissim, rbc) in expect {
            assert_eq!(iv.color_code(), color);
            assert_eq!(color_to_vissim_state(color), vissim);
            let mut g = [RbcSignalGroup {
                id: 1,
                state: 0,
                flag: true,
            }];
            set_signal_group_state(&mut g, 1, vissim, false).unwrap();
            assert_eq!((g[0].state, g[0].flag), (rbc, false));
        }
        assert_eq!(color_to_vissim_state(4), 4);
        assert_eq!(color_to_vissim_state(99), 4);
    }

    #[test]
    fn rejects_bad_config() {
        assert_eq!(
            RbcRuntime::new(vec![phase(1, 4, 0, false)]).err(),
            Some(RuntimeError::RingOutOfRange { sg_id: 1, ring: 4 })
        );
        assert_eq!(
            RbcRuntime::new(vec![phase(1, 0, 0, false), phase(1, 1, 0, false)]).err(),
            Some(RuntimeError::DuplicateSignalGroup(1))
        );
    }

    #[test]
    fn rests_in_red_without_calls() {
        let mut rt = RbcRuntime::new(vec![phase(2, 0, 0, false), phase(4, 0, 1, false)]).unwrap();
        let outs = run(&mut rt, 5, |_| vec![]);
        for o in outs.last().unwrap() {
            assert_eq!(
                (o.interval, o.vissim_state, o.rbc_state),
                (Interval::Red, 8, 3)
            );
        }
        assert_eq!(rt.time(), 50);
    }

    #[test]
    fn two_ring_barrier_cycle() {
        let cfg = vec![
            phase(2, 0, 0, true),
            phase(4, 0, 1, false),
            phase(6, 1, 0, true),
            phase(8, 1, 1, false),
        ];
        let mut rt = RbcRuntime::new(cfg.clone()).unwrap();
        let act = |s: usize| if s == 10 { vec![4] } else { vec![] };
        let outs = run(&mut rt, 25, act);
        let at = |s: usize, sg| interval(&outs[s - 1], sg);

        // Recalls start 2 and 6 together, which rest in green without a conflicting call.
        assert_eq!((at(1, 2), at(1, 6)), (Interval::Green, Interval::Green));
        assert_eq!((at(9, 2), at(9, 6)), (Interval::Green, Interval::Green));
        // Call on 4 at step 10: both rings gap out together.
        assert_eq!((at(10, 2), at(10, 6)), (Interval::Yellow, Interval::Yellow));
        assert_eq!(at(13, 2), Interval::RedClearance);
        assert_eq!(at(14, 2), Interval::RedClearance);
        // Barrier crossed: 4 green, 8 (no call) stays red.
        assert_eq!(
            (at(15, 2), at(15, 4), at(15, 8)),
            (Interval::Red, Interval::Green, Interval::Red)
        );
        // Recall calls on 2/6 make 4 gap out after min green.
        assert_eq!(at(19, 4), Interval::Green);
        assert_eq!(at(20, 4), Interval::Yellow);
        assert_eq!(at(25, 4), Interval::Red);
        assert_eq!((at(25, 2), at(25, 6)), (Interval::Green, Interval::Green));
        assert_eq!(outs[24][0].rbc_state, 0);
        assert_eq!(rt.groups()[1].state, 3);

        // Deterministic: same inputs, same outputs.
        let mut again = RbcRuntime::new(cfg).unwrap();
        assert_eq!(run(&mut again, 25, act), outs);
    }

    #[test]
    fn extension_until_max_out_then_next_phase() {
        let cfg = vec![
            PhaseConfig {
                max_green: 100,
                ..phase(1, 0, 0, true)
            },
            phase(2, 0, 0, false),
        ];
        let mut rt = RbcRuntime::new(cfg).unwrap();
        // Detector on 1 every step keeps the gap at 0; 2 is called throughout.
        let outs = run(&mut rt, 16, |_| vec![1, 2]);
        let at = |s: usize, sg| interval(&outs[s - 1], sg);
        assert_eq!(at(1, 1), Interval::Green);
        assert_eq!(at(10, 1), Interval::Green);
        assert_eq!(at(11, 1), Interval::Yellow); // max-out at 10 s
        assert_eq!(at(14, 1), Interval::RedClearance);
        assert_eq!((at(16, 1), at(16, 2)), (Interval::Red, Interval::Green));
    }

    #[test]
    fn gap_out_after_min_green() {
        let mut rt = RbcRuntime::new(vec![phase(1, 0, 0, true), phase(2, 0, 0, false)]).unwrap();
        let outs = run(&mut rt, 6, |s| if s == 1 { vec![2] } else { vec![] });
        assert_eq!(interval(&outs[4], 1), Interval::Green);
        assert_eq!(interval(&outs[5], 1), Interval::Yellow);
    }
}
