//! Conflict gap-acceptance dispatch, ported from the VISSIM 2027 decompile of
//! `ConflictAreaSimulator::CheckConflictAreaGap` (0x18004aea0) and
//! `CConflictAreaInteractionCrossing::HandleCrossing` (0x18004d910).
//!
//! Only control flow proven by the decompile is ported. Callees that are not
//! decompiled/understood are injected through traits or closures:
//!   - `FUN_18004db20` (crossing state classifier)        -> `CrossingState` input
//!   - `HandleCrossingWithRightOfWay` (0x180048d40)       -> `has_right_of_way` closure
//!   - `FUN_18004d630` (state 5), `FUN_18004b0c0` (merge), `FUN_18004afd0` (default)
//!     -> closures, results passed through unchanged.
//! Fields marked UNPROVEN have a verified offset/usage but a guessed meaning.

/// `LaneConflictType`: 0 crossing, 1 merging, 2 default (proven by the switch).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaneConflictType {
    Crossing = 0,
    Merging = 1,
    Default = 2,
}

/// Output struct written through `in_RDX`: byte +0x00, byte +0x10, f64 +0x18, byte +0x20.
/// The decompile shows an optional-like layout; field names are UNPROVEN.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConflictAreaResult {
    /// UNPROVEN meaning (+0x00): "may proceed / has right of way". Set 1 in cases 0,1,2 and
    /// the same-link shortcut, 0 in case 4.
    pub may_proceed: bool,
    /// UNPROVEN meaning (+0x10): always 0 in every path ported here.
    pub flag_0x10: bool,
    /// UNPROVEN meaning (+0x18/+0x20): gap value with presence flag at +0x20
    /// (the doc lists +0x08/+0x10/+0x20, which disagrees with the decompile).
    pub gap: Option<f64>,
}

/// `FUN_18004db20` result. Switch values 0..=5 are proven; names are UNPROVEN.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrossingState {
    /// case 0: result = {1, 0, gap = vehicle.field_0x40 + self.field_0x18, present}
    S0 = 0,
    /// case 1: {1, 0, none}
    S1 = 1,
    /// case 2: {1, 0, none}
    S2 = 2,
    /// case 3: delegate to `HandleCrossingWithRightOfWay`
    S3 = 3,
    /// case 4: {0, 0, none}
    S4 = 4,
    /// case 5: delegate to `FUN_18004d630`
    S5 = 5,
}

/// Inputs of `CConflictAreaInteractionCrossing::HandleCrossing`.
pub struct CrossingInput {
    pub state: CrossingState,
    /// `*(double*)(*(this) + 0x40)`, field of the own vehicle (UNPROVEN meaning).
    pub own_vehicle_f64_0x40: f64,
    /// `*(double*)(this + 0x18)` (UNPROVEN meaning).
    pub f64_0x18: f64,
}

/// 0x18004d910. Diagnostics push (`this+0x60`) is omitted: it only logs a string.
pub fn handle_crossing(
    input: &CrossingInput,
    has_right_of_way: impl FnOnce() -> ConflictAreaResult,
    state5: impl FnOnce() -> ConflictAreaResult,
) -> ConflictAreaResult {
    match input.state {
        CrossingState::S0 => ConflictAreaResult {
            may_proceed: true,
            flag_0x10: false,
            gap: Some(input.own_vehicle_f64_0x40 + input.f64_0x18),
        },
        CrossingState::S1 | CrossingState::S2 => ConflictAreaResult {
            may_proceed: true,
            flag_0x10: false,
            gap: None,
        },
        CrossingState::S3 => has_right_of_way(),
        CrossingState::S4 => ConflictAreaResult {
            may_proceed: false,
            flag_0x10: false,
            gap: None,
        },
        CrossingState::S5 => state5(),
    }
}

/// Inputs of `ConflictAreaSimulator::CheckConflictAreaGap`.
pub struct CheckGapInput {
    /// `CLaneConflict::GetType(conflict)`.
    pub conflict_type: LaneConflictType,
    /// `this+0x08` identity of the conflicting vehicle's link (compared by pointer in C++).
    pub conflict_vehicle_link: usize,
    /// lane-conflict struct +0x08 / +0x10 (the two links).
    pub links: [usize; 2],
    /// key at `+0x20` of each link in `links` (same order).
    pub link_keys: [u64; 2],
    /// `*(*this + 0x20)`: same key of the own vehicle's link.
    pub own_key: u64,
}

/// Err = the C++ calls the noreturn `FUN_180106550` (conflict vehicle link is neither link).
pub fn check_conflict_area_gap(
    input: &CheckGapInput,
    crossing: impl FnOnce() -> ConflictAreaResult,
    merging: impl FnOnce() -> ConflictAreaResult,
    default: impl FnOnce() -> ConflictAreaResult,
) -> Result<ConflictAreaResult, &'static str> {
    if input.conflict_type != LaneConflictType::Default {
        let [l0, l1] = input.links;
        let other_key = if input.conflict_vehicle_link == l0 {
            input.link_keys[1]
        } else if input.conflict_vehicle_link == l1 {
            input.link_keys[0]
        } else {
            return Err("conflict vehicle link matches neither lane-conflict link");
        };
        if other_key == input.own_key {
            return Ok(ConflictAreaResult {
                may_proceed: true,
                flag_0x10: false,
                gap: None,
            });
        }
        return Ok(match input.conflict_type {
            LaneConflictType::Crossing => crossing(),
            LaneConflictType::Merging => merging(),
            LaneConflictType::Default => unreachable!(),
        });
    }
    Ok(default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(p: bool, g: Option<f64>) -> ConflictAreaResult {
        ConflictAreaResult {
            may_proceed: p,
            flag_0x10: false,
            gap: g,
        }
    }

    #[test]
    fn crossing_states() {
        let mk = |s| CrossingInput {
            state: s,
            own_vehicle_f64_0x40: 1.5,
            f64_0x18: 2.0,
        };
        let no = || r(false, Some(-1.0));
        assert_eq!(
            handle_crossing(&mk(CrossingState::S0), no, no),
            r(true, Some(3.5))
        );
        assert_eq!(
            handle_crossing(&mk(CrossingState::S1), no, no),
            r(true, None)
        );
        assert_eq!(
            handle_crossing(&mk(CrossingState::S2), no, no),
            r(true, None)
        );
        assert_eq!(handle_crossing(&mk(CrossingState::S3), no, no), no());
        assert_eq!(
            handle_crossing(&mk(CrossingState::S4), no, no),
            r(false, None)
        );
        assert_eq!(
            handle_crossing(&mk(CrossingState::S5), no, || r(true, Some(9.0))),
            r(true, Some(9.0))
        );
    }

    #[test]
    fn dispatch() {
        let base = |t, cv| CheckGapInput {
            conflict_type: t,
            conflict_vehicle_link: cv,
            links: [10, 20],
            link_keys: [1, 2],
            own_key: 2,
        };
        let c = || r(false, Some(1.0));
        let m = || r(false, Some(2.0));
        let d = || r(false, Some(3.0));
        // conflict vehicle on link 20 -> other key = 1 != own 2 -> dispatch
        assert_eq!(
            check_conflict_area_gap(&base(LaneConflictType::Crossing, 20), c, m, d),
            Ok(c())
        );
        assert_eq!(
            check_conflict_area_gap(&base(LaneConflictType::Merging, 20), c, m, d),
            Ok(m())
        );
        // on link 10 -> other key = 2 == own -> shortcut
        assert_eq!(
            check_conflict_area_gap(&base(LaneConflictType::Crossing, 10), c, m, d),
            Ok(r(true, None))
        );
        // default type skips the link checks entirely
        assert_eq!(
            check_conflict_area_gap(&base(LaneConflictType::Default, 99), c, m, d),
            Ok(d())
        );
        assert!(check_conflict_area_gap(&base(LaneConflictType::Crossing, 99), c, m, d).is_err());
    }
}
