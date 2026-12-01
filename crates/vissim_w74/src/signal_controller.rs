//! Two-stage internal signal controller glue on top of [`crate::signal_real`].
//!
//! Sources (Simulation.dll decompile):
//! - `CInternalTwoStageSignalController::Start` (0x1803b23c0)
//! - `SchalteAlleSignalgeber` (0x1803d0370), the stop-sign "only on red" loop.
//!
//! Field meanings beyond the offsets are UNPROVEN, as in `signal_real`.

use crate::signal_real::{SignalGroupSim, State, Timings, update_signal_groups};

/// Controller state: groups at +0x10 (default) / +0x18 (calling), flag byte +0x20.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TwoStageController {
    pub default: SignalGroupSim,
    pub calling: SignalGroupSim,
    /// byte +0x20
    pub flag: bool,
}

impl TwoStageController {
    /// `Start`: default group's `next` = 3, calling group's `next` = 1, flag cleared.
    /// The decompile writes only `next` (+4); `current`/times are left as the groups hold them.
    pub fn start(mut default: SignalGroupSim, mut calling: SignalGroupSim) -> Self {
        default.next = 3;
        calling.next = 1;
        Self {
            default,
            calling,
            flag: false,
        }
    }

    /// `UpdateSignalGroups` on the owned groups.
    pub fn update(&mut self, sim_time: f64) {
        update_signal_groups(self.flag, &mut self.default, &mut self.calling, sim_time);
    }
}

/// `SchalteAlleSignalgeber` loop body: every stop sign flagged `GetOnlyOnRed`
/// copies its signal group's current state (+0x4f8) into its target slot (+0x48).
/// `signs` = (only_on_red, group_current_state, target_slot).
pub fn switch_stop_signs(signs: &mut [(bool, State, State)]) {
    for s in signs.iter_mut() {
        if s.0 {
            s.2 = s.1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grp(cur: State) -> SignalGroupSim {
        SignalGroupSim::new(
            cur,
            Timings {
                t38: 5.0,
                t48: 2.0,
                t50: 3.0,
                t58: 4.0,
                t78: 1.0,
            },
        )
    }

    #[test]
    fn start_sets_next_and_clears_flag() {
        let c = TwoStageController::start(grp(9), grp(9));
        assert_eq!((c.default.next, c.calling.next, c.flag), (3, 1, false));
        assert_eq!((c.default.current, c.calling.current), (9, 9));
    }

    #[test]
    fn update_expires_state_2() {
        let mut c = TwoStageController::start(grp(2), grp(1));
        c.update(3.0);
        assert_eq!(c.default.next, 3);
    }

    #[test]
    fn stop_signs_only_on_red() {
        let mut v = [(true, 3, 0), (false, 4, 7)];
        switch_stop_signs(&mut v);
        assert_eq!((v[0].2, v[1].2), (3, 7));
    }
}
