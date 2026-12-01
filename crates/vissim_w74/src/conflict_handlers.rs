//! Conflict-area leaf handlers, ported from the VISSIM 2027 `Simulation.dll` decompile:
//!   - `HandleCrossingWithRightOfWay`                      (0x180048d40)
//!   - `CConflictAreaInteractionCrossing` state-5 handler  (0x18004d630, `FUN_18004d630`)
//!   - merging handler                                     (0x18004b0c0, `FUN_18004b0c0`)
//!   - default/branching handler                           (0x18004afd0, `FUN_18004afd0`)
//!
//! These are the callees `conflict_gap.rs` injects as closures. Undecompiled callees are
//! injected again as closures; raw object fields are passed as typed values named by offset.

/// `ConflictAreaResult` as written by these four functions:
/// byte +0x00, `std::optional<double>` at +0x08 (engaged flag +0x10),
/// `std::optional<double>` at +0x18 (engaged flag +0x20). Field meanings are UNPROVEN.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConflictResult {
    /// +0x00 (UNPROVEN meaning: "may proceed").
    pub flag: bool,
    /// +0x08/+0x10. Only `HandleCrossingWithRightOfWay` engages it.
    pub gap_0x08: Option<f64>,
    /// +0x18/+0x20.
    pub gap_0x18: Option<f64>,
}

impl ConflictResult {
    const fn plain(flag: bool) -> Self {
        Self {
            flag,
            gap_0x08: None,
            gap_0x18: None,
        }
    }
}

/// `std::logic_error("invalid enum value")` thrown by the switches below.
pub const INVALID_ENUM: &str = "invalid enum value";

/// Diagnostics message list (`DiagnosticsSingleLaneConflictInfo + 0x38`, a `vector<wstring>`).
/// `None` mirrors a null diagnostics pointer.
pub type Diagnostics<'a> = Option<&'a mut Vec<String>>;

fn log(diag: &mut Diagnostics<'_>, msg: impl Into<String>) {
    if let Some(d) = diag.as_deref_mut() {
        d.push(msg.into());
    }
}

// ---------------------------------------------------------------------------
// HandleCrossingWithRightOfWay (0x180048d40)
// ---------------------------------------------------------------------------

/// The blocking conflicting vehicle returned by input vslot +0x20.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockingVehicle {
    /// `FUN_180055190(vehicle)`: text substituted for `%s` in the diagnostics message.
    pub description: String,
    /// `*(double*)(vehicle + 0x20)` (UNPROVEN meaning: gap/distance to it).
    pub f64_0x20: f64,
}

/// `IConflictAreaCrossingHasRightOfWayInput` virtual getters, by vtable slot.
/// The getters are const and treated as side-effect free, so they are plain values.
#[derive(Clone, Debug, PartialEq)]
pub struct CrossingRowInput {
    pub slot_0x08: bool,
    pub slot_0x10: bool,
    pub slot_0x18: bool,
    pub blocking_vehicle: Option<BlockingVehicle>,
    /// Only read when a blocking vehicle exists.
    pub slot_0x28: f64,
}

pub fn handle_crossing_with_right_of_way(
    input: &CrossingRowInput,
    mut diag: Diagnostics<'_>,
) -> ConflictResult {
    if input.slot_0x08 && (input.slot_0x10 || !input.slot_0x18) {
        log(&mut diag, "Avoid blocking minor flow");
        return ConflictResult::plain(false);
    }
    match &input.blocking_vehicle {
        None => {
            log(&mut diag, "No blocking conflicting vehicle");
            ConflictResult::plain(true)
        }
        Some(v) => {
            // shortcut: assumes MessageWithArgs substitutes `%s` verbatim; upgrade once
            // FUN_1800156c0 is decompiled.
            log(
                &mut diag,
                format!("Conflicting {} blocks or can't/won't stop", v.description),
            );
            let d1 = v.f64_0x20;
            let d4 = input.slot_0x28;
            if d1 <= d4 {
                ConflictResult {
                    flag: false,
                    gap_0x08: Some(d1),
                    gap_0x18: None,
                }
            } else {
                ConflictResult::plain(false)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// FUN_18004d630: CConflictAreaInteractionCrossing state-5 handler
// ---------------------------------------------------------------------------

/// Inputs of `FUN_18004d630`. The enum comes from `FUN_18004dee0(this, &out)`.
pub struct State5Input {
    /// `FUN_18004dee0` enum (`out + 8`); valid range 0..=10.
    pub kind: i32,
    /// `*(double*)(*this + 0x40)`, own-vehicle field (UNPROVEN meaning).
    pub own_vehicle_f64_0x40: f64,
    /// `this + 0x18`, read as f64 like `conflict_gap::handle_crossing` case 0.
    pub f64_0x18: f64,
}

/// `case0` = `FUN_18004d370(this, out, ptr)`; `fun_18004dc90` = `FUN_18004dc90(this)`.
// shortcut: the diagnostics message built when `this + 0x60` is non-null is skipped (its
// text comes from undecompiled FUN_18004b550/FUN_18004ce60/FUN_18004c0f0); port with them.
pub fn handle_crossing_state5(
    input: &State5Input,
    case0: impl FnOnce() -> ConflictResult,
    fun_18004dc90: impl FnOnce() -> bool,
) -> Result<ConflictResult, &'static str> {
    let gap = || input.own_vehicle_f64_0x40 + input.f64_0x18;
    Ok(match input.kind {
        0 => case0(),
        1 | 2 | 4 | 5 | 7 | 8 => ConflictResult::plain(false),
        3 => ConflictResult {
            flag: true,
            gap_0x08: None,
            gap_0x18: if fun_18004dc90() { None } else { Some(gap()) },
        },
        6 | 9 => ConflictResult::plain(true),
        10 => ConflictResult {
            flag: true,
            gap_0x08: None,
            gap_0x18: Some(gap()),
        },
        _ => return Err(INVALID_ENUM),
    })
}

// ---------------------------------------------------------------------------
// FUN_18004b0c0: merging handler
// ---------------------------------------------------------------------------

/// `MergingType` classification computed inline (values 0..=4 proven by the switch;
/// names recovered from the diagnostics strings).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergingType {
    IsInsideLaneConflict = 0,
    IgnoresLaneConflictIllegally = 1,
    HasRightOfWay = 2,
    YieldWithoutSeeingApproachingVehicles = 3,
    Yield = 4,
}

impl MergingType {
    pub fn name(self) -> &'static str {
        match self {
            Self::IsInsideLaneConflict => "MergingType::IsInsideLaneConflict",
            Self::IgnoresLaneConflictIllegally => "MergingType::IgnoresLaneConflictIllegally",
            Self::HasRightOfWay => "MergingType::HasRightOfWay",
            Self::YieldWithoutSeeingApproachingVehicles => {
                "MergingType::YieldWithoutSeeingApproachingVehicles"
            }
            Self::Yield => "MergingType::Yield",
        }
    }
}

/// Which link of the lane conflict (`this+0x38 -> +0x08` / `+0x10`) equals `this+0x08`.
/// Neither is a fatal error in C++ (`FUN_1801064a0`, no return); the caller must decide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictSide {
    First,
    Second,
}

/// Raw inputs of `FUN_18004b0c0` (`this` = `ConflictAreaSimulator`).
pub struct MergingInput {
    pub side: ConflictSide,
    /// `*(int*)(laneConflictData + 0x58)`; right of way when 1 (first side) / 2 (second side).
    pub row_kind_0x58: i32,
    /// `*(double*)(laneConflictData + 0x28)` (first side) / `+0x30` (second side).
    pub data_f64_0x28: f64,
    pub data_f64_0x30: f64,
    /// `*(double*)(this->[+0x08] + 0x10)` and `+0x40`.
    pub link_f64_0x10: f64,
    pub link_f64_0x40: f64,
    /// `*(double*)(this->[+0x00] + 0x10)`, `+0x108`, `+0x4f8`.
    pub own_f64_0x10: f64,
    pub own_f64_0x108: f64,
    pub own_f64_0x4f8: f64,
    /// `*(double*)(this + 0x10)`.
    pub this_f64_0x10: f64,
    /// `*(bool*)(this + 0x20)`.
    pub this_bool_0x20: bool,
}

pub fn classify_merging(input: &MergingInput) -> MergingType {
    let has_row = match input.side {
        ConflictSide::First => input.row_kind_0x58 == 1,
        ConflictSide::Second => input.row_kind_0x58 == 2,
    };
    let d = (input.link_f64_0x10 - input.own_f64_0x10) - input.this_f64_0x10;
    let d1 = input.link_f64_0x40;
    if !(d1 <= d || !input.this_bool_0x20) {
        return MergingType::IsInsideLaneConflict;
    }
    if !(input.own_f64_0x108 - input.own_f64_0x4f8 <= d - d1) {
        return MergingType::IgnoresLaneConflictIllegally;
    }
    if has_row {
        return MergingType::HasRightOfWay;
    }
    let extra = match input.side {
        ConflictSide::First => input.data_f64_0x28,
        ConflictSide::Second => input.data_f64_0x30,
    };
    if d <= d1 + extra {
        MergingType::Yield
    } else {
        MergingType::YieldWithoutSeeingApproachingVehicles
    }
}

/// `has_row` = `FUN_18004a880(this)`, `yield_` = `FUN_18004a040(this)`; both return the +0x00 byte.
pub fn handle_merging(
    input: &MergingInput,
    mut diag: Diagnostics<'_>,
    has_row: impl FnOnce() -> bool,
    yield_: impl FnOnce() -> bool,
) -> ConflictResult {
    let kind = classify_merging(input);
    log(&mut diag, kind.name());
    ConflictResult::plain(match kind {
        MergingType::IsInsideLaneConflict | MergingType::IgnoresLaneConflictIllegally => true,
        MergingType::HasRightOfWay => has_row(),
        MergingType::YieldWithoutSeeingApproachingVehicles => false,
        MergingType::Yield => yield_(),
    })
}

// ---------------------------------------------------------------------------
// FUN_18004afd0: default (branching) handler
// ---------------------------------------------------------------------------

pub fn handle_branching(mut diag: Diagnostics<'_>) -> ConflictResult {
    log(&mut diag, "Branching never blocks");
    ConflictResult::plain(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(a: bool, b: bool, c: bool, veh: Option<(f64, f64)>) -> CrossingRowInput {
        CrossingRowInput {
            slot_0x08: a,
            slot_0x10: b,
            slot_0x18: c,
            blocking_vehicle: veh.map(|(g, _)| BlockingVehicle {
                description: "vehicle 7".into(),
                f64_0x20: g,
            }),
            slot_0x28: veh.map_or(0.0, |(_, l)| l),
        }
    }

    #[test]
    fn row_avoid_blocking_minor_flow() {
        let mut log = Vec::new();
        let r = handle_crossing_with_right_of_way(&row(true, false, false, None), Some(&mut log));
        assert_eq!(r, ConflictResult::plain(false));
        assert_eq!(log, ["Avoid blocking minor flow"]);
        // a && !b && c falls through to the vehicle check.
        let r = handle_crossing_with_right_of_way(&row(true, false, true, None), None);
        assert_eq!(r, ConflictResult::plain(true));
    }

    #[test]
    fn row_blocking_vehicle_compares_gap() {
        let mut log = Vec::new();
        let r = handle_crossing_with_right_of_way(
            &row(false, false, false, Some((3.0, 3.0))),
            Some(&mut log),
        );
        assert_eq!(
            r,
            ConflictResult {
                flag: false,
                gap_0x08: Some(3.0),
                gap_0x18: None
            }
        );
        assert_eq!(log, ["Conflicting vehicle 7 blocks or can't/won't stop"]);
        let r = handle_crossing_with_right_of_way(&row(false, true, true, Some((3.5, 3.0))), None);
        assert_eq!(r, ConflictResult::plain(false));
    }

    #[test]
    fn state5_switch() {
        let i = State5Input {
            kind: 10,
            own_vehicle_f64_0x40: 1.5,
            f64_0x18: 2.0,
        };
        let c0 = || ConflictResult::plain(true);
        assert_eq!(
            handle_crossing_state5(&i, c0, || true),
            Ok(ConflictResult {
                flag: true,
                gap_0x08: None,
                gap_0x18: Some(3.5)
            })
        );
        let k = |kind| State5Input { kind, ..i };
        assert_eq!(
            handle_crossing_state5(&k(3), c0, || false)
                .unwrap()
                .gap_0x18,
            Some(3.5)
        );
        assert_eq!(
            handle_crossing_state5(&k(3), c0, || true),
            Ok(ConflictResult::plain(true))
        );
        assert_eq!(
            handle_crossing_state5(&k(7), c0, || true),
            Ok(ConflictResult::plain(false))
        );
        assert_eq!(
            handle_crossing_state5(&k(9), c0, || true),
            Ok(ConflictResult::plain(true))
        );
        assert_eq!(
            handle_crossing_state5(&k(11), c0, || true),
            Err(INVALID_ENUM)
        );
    }

    fn merge() -> MergingInput {
        MergingInput {
            side: ConflictSide::First,
            row_kind_0x58: 0,
            data_f64_0x28: 5.0,
            data_f64_0x30: 1.0,
            link_f64_0x10: 20.0,
            link_f64_0x40: 4.0,
            own_f64_0x10: 8.0,
            own_f64_0x108: 3.0,
            own_f64_0x4f8: 1.0,
            this_f64_0x10: 2.0,
            this_bool_0x20: true,
        }
    }

    #[test]
    fn merging_classification() {
        // d = (20 - 8) - 2 = 10, d1 = 4, d - d1 = 6 >= 3 - 1.
        let m = merge();
        assert_eq!(
            classify_merging(&m),
            MergingType::YieldWithoutSeeingApproachingVehicles
        ); // 10 > 4 + 5
        let m2 = MergingInput {
            side: ConflictSide::Second,
            ..merge()
        };
        assert_eq!(
            classify_merging(&m2),
            MergingType::YieldWithoutSeeingApproachingVehicles
        );
        let m3 = MergingInput {
            side: ConflictSide::Second,
            row_kind_0x58: 2,
            ..merge()
        };
        assert_eq!(classify_merging(&m3), MergingType::HasRightOfWay);
        let m4 = MergingInput {
            own_f64_0x108: 8.0,
            ..merge()
        };
        assert_eq!(
            classify_merging(&m4),
            MergingType::IgnoresLaneConflictIllegally
        );
        let m5 = MergingInput {
            link_f64_0x40: 11.0,
            ..merge()
        };
        assert_eq!(classify_merging(&m5), MergingType::IsInsideLaneConflict);
        let m6 = MergingInput {
            this_bool_0x20: false,
            ..m5
        };
        assert_eq!(
            classify_merging(&m6),
            MergingType::IgnoresLaneConflictIllegally
        );
    }

    #[test]
    fn merging_dispatch_and_log() {
        let mut log = Vec::new();
        let r = handle_merging(&merge(), Some(&mut log), || unreachable!(), || true);
        assert_eq!(r, ConflictResult::plain(false));
        assert_eq!(log, ["MergingType::YieldWithoutSeeingApproachingVehicles"]);
        let m = MergingInput {
            side: ConflictSide::Second,
            ..merge()
        };
        assert_eq!(
            handle_merging(&m, None, || true, || true),
            ConflictResult::plain(false)
        );
    }

    #[test]
    fn branching_never_blocks() {
        let mut log = Vec::new();
        assert_eq!(
            handle_branching(Some(&mut log)),
            ConflictResult::plain(true)
        );
        assert_eq!(log, ["Branching never blocks"]);
    }
}
