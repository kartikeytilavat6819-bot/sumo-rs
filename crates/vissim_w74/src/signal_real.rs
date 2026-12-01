//! Signal-group state logic recovered from Simulation.dll (VISSIM 2027 decompile).
//!
//! Sources: `CSignalGroupSimData::SetCurrentState` (0x1803c4a80),
//! `CInternalTwoStageSignalController::UpdateSignalGroups` (0x1803b24e0) and the
//! un-named helper `FUN_1803b20b0` (0x1803b20b0, ported as [`advance_next_state`]).
//!
//! Numeric state codes are taken verbatim from the decompile. Their symbolic
//! names are NOT proven: constants below are labelled UNPROVEN guesses only.

/// `SignalizationState` raw value. Names of the constants are UNPROVEN.
pub type State = i32;
/// UNPROVEN name; code 1 (decompile: `Start` sets calling group to 1).
pub const S1: State = 1;
pub const S2: State = 2;
/// Code 3 is what `Start` sets for the default group.
pub const S3: State = 3;
pub const S4: State = 4;
pub const S9: State = 9;

/// Timing record found at group+0x510. Field names are UNPROVEN (offset-based).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timings {
    /// UNPROVEN: +0x38 — used only in the "flag set, default group in state 3" trigger.
    pub t38: f64,
    /// UNPROVEN: +0x48 — duration of state 4; chooses 4 vs 1 on leaving 3/9.
    pub t48: f64,
    /// UNPROVEN: +0x50 — duration of state 2; state 1 -> 3 if <= 0 else 2.
    pub t50: f64,
    /// UNPROVEN: +0x58 — duration of state 9; state 3 -> 9 if > 0.
    pub t58: f64,
    /// UNPROVEN: +0x78 — hand-over delay between the two groups.
    pub t78: f64,
}

/// `CSignalGroupSimData` subset: +0x4 next, +0x4f8 current, +0x500 / +0x508 change times.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SignalGroupSim {
    /// +0x04 (UNPROVEN meaning: pending/next state).
    pub next: State,
    /// +0x4f8
    pub current: State,
    /// +0x500 simulation time of last change
    pub since: f64,
    /// +0x508 previous `since`
    pub prev_since: f64,
    /// *(+0x510)
    pub timings: Timings,
}

impl SignalGroupSim {
    pub fn new(current: State, timings: Timings) -> Self {
        Self {
            next: current,
            current,
            since: 0.0,
            prev_since: 0.0,
            timings,
        }
    }

    /// `CSignalGroupSimData::SetCurrentState(state, param_2)`; `param_2` suppresses the timestamp update.
    pub fn set_current_state(&mut self, state: State, keep_time: bool, sim_time: f64) {
        if self.current != state && !keep_time {
            self.prev_since = self.since;
            self.since = sim_time;
        }
        self.current = state;
    }

    fn elapsed(&self, sim_time: f64) -> f64 {
        sim_time - self.since
    }
}

/// `FUN_1803b20b0`: writes `next` for one group according to its current state.
pub fn advance_next_state(g: &mut SignalGroupSim, sim_time: f64) {
    let t = g.timings;
    let el = g.elapsed(sim_time) + 1e-06;
    match g.current {
        1 => g.next = if t.t50 <= 0.0 { 3 } else { 2 },
        2 => {
            if el >= t.t50 {
                g.next = 3;
            }
        }
        3 => {
            g.next = if t.t58 <= 0.0 {
                if 0.0 < t.t48 { 4 } else { 1 }
            } else {
                9
            };
        }
        4 => {
            if el >= t.t48 {
                g.next = 1;
            }
        }
        9 => {
            if t.t58 <= el {
                g.next = if 0.0 < t.t48 { 4 } else { 1 };
            }
        }
        _ => {}
    }
}

/// Part of the trigger shared by both groups: current in {2,4,9} (mask 0x214).
fn in_timed_state(cur: State) -> bool {
    (0..10).contains(&cur) && (0x214u32 >> cur) & 1 != 0
}

/// `CInternalTwoStageSignalController::UpdateSignalGroups`.
/// `flag` is byte +0x20; `default`/`calling` are the groups at +0x10/+0x18.
pub fn update_signal_groups(
    flag: bool,
    default: &mut SignalGroupSim,
    calling: &mut SignalGroupSim,
    sim_time: f64,
) {
    let eps = 1e-06;
    default.next = default.current;
    calling.next = calling.current;

    if in_timed_state(default.current)
        || (flag && default.current == 3 && default.timings.t38 <= default.elapsed(sim_time) + eps)
    {
        advance_next_state(default, sim_time);
    }
    if in_timed_state(calling.current)
        || (!flag && calling.current == 3 && calling.timings.t38 <= calling.elapsed(sim_time) + eps)
    {
        advance_next_state(calling, sim_time);
    }

    let el_c = calling.elapsed(sim_time);
    let el_d = default.elapsed(sim_time);
    let calling_first = if el_c == el_d {
        calling.current != 1
    } else {
        el_c < el_d
    };
    if calling_first {
        let skip = if calling.current == 1 {
            el_c + eps < calling.timings.t78
        } else {
            calling.next != 1 || calling.timings.t78 != 0.0
        };
        if !skip {
            advance_next_state(default, sim_time);
        }
    }

    let calling_first = if el_c == el_d {
        calling.current != 1
    } else {
        el_c < el_d
    };
    if !calling_first {
        if default.current == 1 {
            if default.timings.t78 <= el_d + eps {
                advance_next_state(calling, sim_time);
            }
        } else if default.next == 1 && default.timings.t78 == 0.0 {
            advance_next_state(calling, sim_time);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tm() -> Timings {
        Timings {
            t38: 5.0,
            t48: 2.0,
            t50: 3.0,
            t58: 4.0,
            t78: 1.0,
        }
    }

    #[test]
    fn set_state_updates_times_only_on_change() {
        let mut g = SignalGroupSim::new(3, tm());
        g.since = 10.0;
        g.set_current_state(3, false, 20.0);
        assert_eq!((g.since, g.prev_since), (10.0, 0.0));
        g.set_current_state(1, true, 20.0);
        assert_eq!((g.current, g.since), (1, 10.0));
        g.set_current_state(2, false, 20.0);
        assert_eq!((g.since, g.prev_since, g.current), (20.0, 10.0, 2));
    }

    #[test]
    fn advance_transitions() {
        let mut g = SignalGroupSim::new(1, tm());
        advance_next_state(&mut g, 0.0);
        assert_eq!(g.next, 2);
        g.timings.t50 = 0.0;
        advance_next_state(&mut g, 0.0);
        assert_eq!(g.next, 3);

        let mut g = SignalGroupSim::new(3, tm());
        advance_next_state(&mut g, 0.0);
        assert_eq!(g.next, 9);
        g.timings.t58 = 0.0;
        advance_next_state(&mut g, 0.0);
        assert_eq!(g.next, 4);
        g.timings.t48 = 0.0;
        advance_next_state(&mut g, 0.0);
        assert_eq!(g.next, 1);

        let mut g = SignalGroupSim::new(2, tm()); // waits for t50 = 3
        g.next = 2;
        advance_next_state(&mut g, 2.0);
        assert_eq!(g.next, 2);
        advance_next_state(&mut g, 3.0);
        assert_eq!(g.next, 3);

        let mut g = SignalGroupSim::new(9, tm()); // waits for t58 = 4, then 4 (t48>0)
        advance_next_state(&mut g, 3.0);
        assert_eq!(g.next, 9);
        advance_next_state(&mut g, 4.0);
        assert_eq!(g.next, 4);
    }

    #[test]
    fn update_default_in_state_2_expires() {
        let mut d = SignalGroupSim::new(2, tm());
        let mut c = SignalGroupSim::new(1, tm());
        update_signal_groups(false, &mut d, &mut c, 3.0);
        assert_eq!(d.next, 3);
    }
}
