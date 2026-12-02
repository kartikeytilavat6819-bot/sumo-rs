//! Winner-ALC gap acceptance (`WinnerLaneChange.cpp`) recovered from the VISSIM 2027
//! `Simulation.dll` decompile (see analysis/lane_change.md).
//!
//! The addresses in the analysis (0x1801ab310, 0x1801abca0/cc0/ce0, 0x1801ac390, 0x1801ac810,
//! 0x1801ab2f0, 0x1801ac1b0/1d0) are only `critical_assert` lambdas. The bodies are their callers:
//! - 0x1801ab550 `DoesFrontVehicleAllowLaneChange` (assert 0x1801ab310): two pure inner checks.
//! - 0x1801abd00 gap check of `FzWechseltSpur_WinnerALCModel` (asserts 0x1801ac1b0/1d0, 0x1801ab2f0).
//! - 0x1801ac270 `ShouldCancelBecauseOfVehiclesFrom2ndNextLane` (assert 0x1801ac390).
//! - 0x1801ac3b0 `MustCancelOngoingLaneChange_WinnerALCModel` (assert 0x1801ac810).
//! 0x1801ab9f0 (`RearAdjacentVehicleReaches...`) is ported in `lane_change.rs` and reused here.
//!
//! Opaque callees are typed inputs (or trait methods). Offsets are on the real vehicle unless
//! said otherwise; "behaviour" is `CDrivingBehavior` (param_2). UNPROVEN = inferred meaning.
//! `critical_assert` is a panic carrying the lambda name, as in `lane_change.rs`.

use crate::lane_change::{RearReachInput, rear_adjacent_reaches_front_earlier};

/// Result of `FUN_1801aaee0` (a `std::variant`; the valueless state that throws via
/// `FUN_180061ff0` is unrepresentable here). Tag 0 / 1 / 2 in the binary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bound {
    /// Tag 0: compared as `-DBL_MAX`.
    NegMax,
    /// Tag 1: compared as `+DBL_MAX`.
    PosMax,
    /// Tag 2. `dist` @+0, `time_limit` @+0x10, `kind` @+0x18 (UNPROVEN meanings).
    Value {
        dist: f64,
        time_limit: f64,
        kind: i32,
    },
}

impl Bound {
    /// The `0xffefffff_ffffffff` / `0x7fefffff_ffffffff` / value mapping used at each comparison.
    pub fn value(&self) -> f64 {
        match *self {
            Bound::NegMax => -f64::MAX,
            Bound::PosMax => f64::MAX,
            Bound::Value { dist, .. } => dist,
        }
    }
}

/// Longitudinal gap to another vehicle by the neighbour entry's direction byte (`+0x39`);
/// inlined in 0x1801ab550 and 0x1801ac3b0. Any other byte hits the no-return `FUN_1801aa970`.
pub fn signed_gap(direction: u8, other_pos: f64, own_pos: f64, offset: f64) -> f64 {
    match direction {
        0 => (other_pos - own_pos) - offset,
        1 => (own_pos - other_pos) + offset,
        _ => panic!("FUN_1801aa970: invalid neighbour direction {direction}"),
    }
}

// ---------------------------------------------------------------------------------------------
// 0x1801ab550 DoesFrontVehicleAllowLaneChange
// ---------------------------------------------------------------------------------------------

/// Inputs of the slow-front-vehicle block in 0x1801ab550 (reached when the front vehicle is a
/// real vehicle, `FUN_1801d5800` is false and param_7 is false).
#[derive(Clone, Copy, Debug)]
pub struct SlowFrontInput {
    /// param_5 minus lane byte `+0x0a` (unsigned arithmetic in the binary).
    pub lane_delta: i32,
    /// `FUN_1801d5620(veh)`.
    pub d5620: bool,
    /// `ComputeGrossDistance(veh, front)`.
    pub gross_distance: f64,
    /// `+0x40`. UNPROVEN: vehicle length.
    pub own_40: f64,
    /// Speed estimate of the front vehicle.
    pub front_speed: f64,
    /// `+0x4f8` and `+0x748`. UNPROVEN: two timestamps/odometers, difference >= 20.
    pub own_4f8: f64,
    pub own_748: f64,
    /// Front vehicle `+0x40`.
    pub front_40: f64,
    /// Front vehicle `+0x74 != 0`. UNPROVEN: front vehicle is changing lanes.
    pub front_74: bool,
    /// Front vehicle `+0x690` (i8). UNPROVEN: its lane-change direction.
    pub front_690: i8,
}

/// True where 0x1801ab550 returns 0 because the slow front vehicle blocks the change.
pub fn front_blocks_as_slow_vehicle(i: &SlowFrontInput) -> bool {
    assert!(
        i.lane_delta.wrapping_add(1) as u32 <= 2,
        "DoesFrontVehicleAllowLaneChange::<lambda_1>"
    );
    !i.d5620
        && i.gross_distance < i.own_40 * 5.0
        && i.front_speed < 5.0
        && 20.0 <= i.own_4f8 - i.own_748
        && (0.0 <= i.gross_distance - i.front_40 || i.front_74)
        && i.front_690 == i.lane_delta as i8
}

/// Closing-rate tail of 0x1801ab550 (param_6 false, param_4 present, `+0xe8 != 0`).
/// `reach_speed` = `FUN_180119c30(veh, param_4, 1.0)`, `other_speed` its speed estimate,
/// `gap` = [`signed_gap`], `safe_distance` = vtable `+0x18` output, `p418` = behaviour `+0x418`.
pub fn front_closing_rate_ok(
    reach_speed: f64,
    other_speed: f64,
    gap: f64,
    safe_distance: f64,
    p418: f64,
) -> bool {
    safe_distance < gap
        && (reach_speed.abs() - other_speed.abs()) / (gap - safe_distance) < 1.0 / p418
}

// ---------------------------------------------------------------------------------------------
// 0x1801abd00 gap check (FzWechseltSpur_WinnerALCModel)
// ---------------------------------------------------------------------------------------------

/// `CDrivingBehavior` fields read by 0x1801abd00. 0x1801abd00 reads them straight from the
/// behaviour. They are filled by the `CDrivingBehaviorBase::Set*` setters of Network.dll, whose
/// stores name each offset (setter address in brackets; `CDrivingBehaviorBase` is at offset 0, as
/// `IsAutomaticLaneChangeActive` reads `+0x458` = `SetAutomaticLaneChange`). They are Automatic
/// Lane Change (ALC) attributes. 0x1801abd00 asserts the car-following model `+0x30 == 4` (ACC,
/// see `ICarFollowingModel::Create`), so a W74 vehicle (`+0x30 == 2`) never reaches this check.
#[derive(Clone, Copy, Debug)]
pub struct GapParams {
    /// `+0xc0` `LookBackDistMax` [0x180abb930]: gap assumed without a rear vehicle (m).
    pub p0c0: f64,
    /// `+0x400` `ALC_delta_v_limit` [0x180abc570] (km/h, divided by 3.6 here).
    pub p400: f64,
    /// `+0x408` `ALC_v_limit_max` [0x180abc580] (km/h).
    pub p408: f64,
    /// `+0x3f0` `ALC_T_r` [0x180abc550]: factor used when the vehicle is not changing (`+0x104 == 0`).
    pub p3f0: f64,
    /// `+0x430` `ALC_T_r_cancel` [0x180abc5d0]: factor used while it is changing.
    pub p430: f64,
    /// `+0x3f8` `ALC_tau_ego_faster_direct` [0x180abc560].
    pub p3f8: f64,
    /// `+800` (0x320) `ACC_StandstillSafetyDistance` [0x180abc370]: minimum distance.
    pub p320: f64,
    /// `+1000` (0x3e8) `ALC_a_d_r_acc` [0x180abc540]: deceleration limit.
    pub p3e8: f64,
    /// `+0x410` `ALC_a_ego_d_f_acc` [0x180abc590].
    pub p410: f64,
}

impl GapParams {
    /// VISSIM 2027 values of the attributes above (`lookBackDistMax`, `alc_delta_v_limit`,
    /// `alc_v_limit_max`, `alc_T_r`, `alc_T_r_cancel`, `alc_tau_ego_faster_direct`,
    /// `acc_StandSafDist`, `alc_a_d_r_acc`, `alc_a_ego_d_f_acc`). All 8 driving behaviours in
    /// Project1.inpx carry these values. UNPROVEN: that the loader stores the .inpx value
    /// unconverted. The `/ 3.6` on `+0x400/+0x408` agrees with km/h storage.
    pub const VISSIM_DEFAULT: GapParams = GapParams {
        p0c0: 150.0,
        p400: 30.0,
        p408: 160.0,
        p3f0: 1.4,
        p430: 0.4,
        p3f8: 1.0,
        p320: 5.0,
        p3e8: -3.0,
        p410: -4.0,
    };
}

/// Rear speed assumed without a rear vehicle: min(`+0x408`, `+0x400` + link `+0x220`), km/h -> m/s.
pub fn no_rear_assumed_speed(p408: f64, p400: f64, link_220: f64) -> f64 {
    let a = p408 / 3.6;
    let b = p400 / 3.6 + link_220 / 3.6;
    if b <= a { b } else { a }
}

/// Deceleration check of 0x1801abd00: false means the gap is rejected.
pub fn decel_ok(
    other_speed: f64,
    own_speed_abs: f64,
    gap: f64,
    changing: bool,
    own_e0: f64,
    p: &GapParams,
) -> bool {
    let dv = other_speed - own_speed_abs;
    if 0.0 < dv {
        let factor = if changing { p.p430 } else { p.p3f0 };
        let need = dv * factor + own_speed_abs * p.p3f8;
        let min = if p.p320 <= need { need } else { p.p320 };
        let rem = gap - min;
        if rem <= 0.0 {
            return false;
        }
        if own_e0 - (dv * dv) / (rem + rem) < p.p3e8 {
            return false;
        }
    }
    true
}

/// Time check at `LAB_1801ac03b` for a `Bound::Value` front entry; false rejects.
/// `front_accel` = front `+0xe0` if real (negated when `+0x5dd`), else 0.0.
/// `floor` = real vehicle `+0x698`.
pub fn front_time_ok(
    kind: i32,
    time_limit: f64,
    own_speed: f64,
    front_speed: f64,
    front_accel: f64,
    p410: f64,
    floor: f64,
) -> bool {
    let mut t = match kind {
        0 => {
            if front_accel == p410 {
                f64::MAX
            } else {
                (own_speed.abs() - front_speed.abs()) / (front_accel - p410)
            }
        }
        1 => -own_speed.abs() / p410,
        _ => panic!("invalid enum value"),
    };
    if t <= floor {
        t = floor;
    }
    !(time_limit <= t)
}

/// Adjacent front vehicle (param_4).
#[derive(Clone, Copy, Debug)]
pub struct AdjFront {
    /// `FUN_1801aaee0(param_4)`.
    pub bound: Bound,
    pub speed: f64,
    /// See [`front_time_ok`].
    pub accel: f64,
}

/// Adjacent rear vehicle (param_5).
#[derive(Clone, Copy, Debug)]
pub struct AdjRear {
    /// Tag bit 1 of the pointer: a real vehicle. Asserted true.
    pub is_real: bool,
    /// Speed estimate.
    pub speed: f64,
    /// `FUN_1801aaa30(veh, rear)`.
    pub gap: f64,
    /// Inputs of `FUN_1801ab9f0(veh, behaviour, param_3, param_5)`.
    pub reach: RearReachInput,
}

#[derive(Clone, Copy, Debug)]
pub struct GapAcceptInput {
    /// Behaviour `+0x30`, asserted == 4.
    pub lc_model: i32,
    /// `+0x104 != 0`. UNPROVEN: a lane change is ongoing.
    pub changing: bool,
    /// param_6.
    pub lateral: bool,
    /// `DoesFrontVehicleAllowLaneChange` (0x1801ab550) for these arguments.
    pub front_allows: bool,
    /// `FUN_1801ab1c0` with behaviour `+0x420/+0x428` (lateral false) or `+0x3d8/+0x3e0` (true).
    pub ab1c0_ok: bool,
    /// param_3 is non-null.
    pub has_param3: bool,
    /// `FUN_1801aaee0(param_3)`; read only when `lateral` and `adj_front` is present.
    pub param3_bound: Bound,
    pub adj_front: Option<AdjFront>,
    pub rear: Option<AdjRear>,
    /// `+0xd8`. UNPROVEN: speed.
    pub own_speed: f64,
    /// `+0xe0`.
    pub own_e0: f64,
    /// `+0x698`.
    pub own_698: f64,
    /// Current link `+0x220` (via `**(+0x20) + 0x18`).
    pub link_220: f64,
    pub params: GapParams,
}

/// 0x1801abd00: true accepts the lane change.
pub fn winner_alc_gap_accept(i: &GapAcceptInput) -> bool {
    assert!(i.lc_model == 4, "FzWechseltSpur_WinnerALCModel::<lambda_1>");
    if let Some(r) = &i.rear {
        assert!(r.is_real, "FzWechseltSpur_WinnerALCModel::<lambda_2>");
    }
    if !i.front_allows || !i.ab1c0_ok {
        return false;
    }
    let p = &i.params;
    if i.lateral {
        let own_abs = i.own_speed.abs();
        let (other_speed, gap) = match &i.rear {
            None => (no_rear_assumed_speed(p.p408, p.p400, i.link_220), p.p0c0),
            Some(r) => {
                if i.has_param3 && r.is_real && rear_adjacent_reaches_front_earlier(&r.reach) {
                    return false;
                }
                (r.speed.abs(), r.gap)
            }
        };
        if !decel_ok(other_speed, own_abs, gap, i.changing, i.own_e0, p) {
            return false;
        }
        let Some(f) = &i.adj_front else {
            return true;
        };
        if f.bound.value() <= i.param3_bound.value() {
            return false;
        }
    }
    // LAB_1801ac03b
    let Some(f) = &i.adj_front else {
        return true;
    };
    match f.bound {
        Bound::NegMax => panic!(
            "CanFinishLaneChangeBeforeReachingAdjacentFrontVehicle_AndDoesntHaveToBrakeTooHard::<lambda_1>"
        ),
        Bound::PosMax => true,
        Bound::Value {
            time_limit, kind, ..
        } => front_time_ok(
            kind,
            time_limit,
            i.own_speed,
            f.speed,
            f.accel,
            p.p410,
            i.own_698,
        ),
    }
}

// ---------------------------------------------------------------------------------------------
// 0x1801ac270 ShouldCancelBecauseOfVehiclesFrom2ndNextLane
// ---------------------------------------------------------------------------------------------

/// Vehicle on the 2nd-next lane (`FUN_1801aacc0(slot)`).
#[derive(Clone, Copy, Debug)]
pub struct SecondLaneVehicle {
    /// Tag bit 1: a real vehicle.
    pub is_real: bool,
    /// `+0x74` (i8). UNPROVEN: its lane-change direction.
    pub lc_dir: i8,
    /// `FUN_1801ac1f0()` (arguments lost in the decompile).
    pub ac1f0: bool,
}

fn keeps(v: Option<&SecondLaneVehicle>, own_dir: i8) -> bool {
    v.is_some_and(|v| v.is_real && v.lc_dir != 0 && !v.ac1f0 && own_dir != v.lc_dir)
}

/// 0x1801ac270. `gap_accept(front_kept, rear_kept)` is 0x1801abd00 called with the kept
/// vehicles (others null), lane `+0x105 + +0x0a` and lateral = param_7.
pub fn should_cancel_2nd_next_lane(
    own_dir: i8,
    front: Option<SecondLaneVehicle>,
    rear: Option<SecondLaneVehicle>,
    gap_accept: impl FnOnce(bool, bool) -> bool,
) -> bool {
    if let Some(r) = &rear {
        assert!(
            r.is_real,
            "ShouldCancelBecauseOfVehiclesFrom2ndNextLane::<lambda_1>"
        );
    }
    let kf = keeps(front.as_ref(), own_dir);
    let kr = keeps(rear.as_ref(), own_dir);
    if !kf && !kr {
        return false;
    }
    !gap_accept(kf, kr)
}

// ---------------------------------------------------------------------------------------------
// 0x1801ac3b0 MustCancelOngoingLaneChange_WinnerALCModel
// ---------------------------------------------------------------------------------------------

/// A neighbour reference: the caller's param_3/param_4, or slot `k` of the param_5 array
/// (`param_5 + 0x20 * k`, k in 0..8). UNPROVEN: even slots are left, 0/1 front, 4/5 rear,
/// 2/3 and 6/7 the 2nd-next lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VehRef {
    Param3,
    Param4,
    Slot(usize),
}

/// Inputs of the final comparison (only when `FUN_1801aacc0(front)` is non-null).
#[derive(Clone, Copy, Debug)]
pub struct TailInput {
    pub direction: u8,
    pub other_pos: f64,
    pub own_pos: f64,
    pub offset: f64,
    /// Vtable `+0x18` output `local_98`.
    pub safe_distance: f64,
}

/// Opaque callees of 0x1801ac3b0.
pub trait MustCancelOps {
    /// 0x1801abd00(param_3, adj_front, rear) with lateral = `FUN_1801d5780(behaviour, dir)`.
    fn gap_accept(&mut self, adj_front: VehRef, rear: VehRef) -> bool;
    /// 0x1801ac270(dir, own_front, front, rear).
    fn should_cancel_2nd(&mut self, own_front: VehRef, front: VehRef, rear: VehRef) -> bool;
    /// `FUN_1801ab0c0` (optional double).
    fn ab0c0(&mut self, v: VehRef) -> Option<f64>;
    /// `FUN_1801aaee0`.
    fn bound(&mut self, v: VehRef) -> Bound;
    /// `FUN_1803ef8d0({behaviour +0x438, low, high}, probe)`.
    fn ef8d0(&mut self, low: f64, high: f64, probe: f64) -> f64;
    fn tail(&mut self, v: VehRef) -> Option<TailInput>;
}

/// 0x1801ac3b0: true cancels the ongoing change. `dir` = `+0x104`, `has_105` = `+0x105 != 0`,
/// `ac1f0` = `FUN_1801ac1f0()`, `p440` = behaviour `+0x440`.
pub fn must_cancel_ongoing(
    dir: i8,
    ac1f0: bool,
    has_105: bool,
    p440: f64,
    ops: &mut impl MustCancelOps,
) -> bool {
    use VehRef::*;
    assert!(
        dir != 0,
        "MustCancelOngoingLaneChange_WinnerALCModel::<lambda_1>"
    );
    let left = dir == 1;
    if ac1f0 {
        if !has_105 {
            return false;
        }
        let (f, r, f2, r2) = if left { (0, 4, 2, 6) } else { (1, 5, 3, 7) };
        if !ops.gap_accept(Slot(f), Slot(r)) {
            return true;
        }
        return ops.should_cancel_2nd(Param3, Slot(f2), Slot(r2));
    }
    let (front, probe, other, f2, r2) = match (has_105, left) {
        (false, true) => (Slot(1), Param4, Slot(5), 0, 4),
        (false, false) => (Slot(0), Param4, Slot(4), 1, 5),
        (true, true) => (Param3, Slot(4), Param4, 2, 6),
        (true, false) => (Param3, Slot(5), Param4, 3, 7),
    };
    let second_lane = match ops.ab0c0(probe) {
        None => true,
        Some(pr) => {
            let low = ops.bound(front).value();
            let high = ops.ab0c0(other).unwrap_or(f64::MAX);
            ops.ef8d0(low, high, pr) <= pr
        }
    };
    if second_lane && !ops.should_cancel_2nd(front, Slot(f2), Slot(r2)) {
        return false;
    }
    match ops.tail(front) {
        None => true,
        Some(t) => {
            t.safe_distance * p440 <= signed_gap(t.direction, t.other_pos, t.own_pos, t.offset)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> GapParams {
        GapParams {
            p0c0: 100.0,
            p400: 36.0,
            p408: 100.0,
            p3f0: 1.0,
            p430: 2.0,
            p3f8: 0.5,
            p320: 2.0,
            p3e8: -3.0,
            p410: -2.0,
        }
    }

    fn reach_never() -> RearReachInput {
        // front speed <= rear speed: returns false immediately.
        RearReachInput {
            own_speed: 10.0,
            reachable_speed: 10.0,
            front_speed: 1.0,
            rear_speed: 2.0,
            accel: 1.0,
            dist_a: 0.0,
            dist_b: 0.0,
            gross_distance: 0.0,
        }
    }

    fn input() -> GapAcceptInput {
        GapAcceptInput {
            lc_model: 4,
            changing: false,
            lateral: false,
            front_allows: true,
            ab1c0_ok: true,
            has_param3: true,
            param3_bound: Bound::NegMax,
            adj_front: None,
            rear: None,
            own_speed: 10.0,
            own_e0: 0.0,
            own_698: 0.0,
            link_220: 36.0,
            params: params(),
        }
    }

    #[test]
    fn vissim_default_decel_check() {
        let p = GapParams::VISSIM_DEFAULT;
        // own 10, rear 15, not changing: need 5 * 1.4 + 10 * 1.0 = 17 > standstill 5.
        // gap 30: rem 13, 0 - 25 / 26 = -0.96 >= -3 -> accept
        assert!(decel_ok(15.0, 10.0, 30.0, false, 0.0, &p));
        // gap 17: rem 0 -> reject
        assert!(!decel_ok(15.0, 10.0, 17.0, false, 0.0, &p));
        // gap 20: rem 3, -25 / 6 = -4.17 < -3 -> reject; 21.2: rem 4.2, -2.98 -> accept
        assert!(!decel_ok(15.0, 10.0, 20.0, false, 0.0, &p));
        assert!(decel_ok(15.0, 10.0, 21.2, false, 0.0, &p));
        // changing uses ALC_T_r_cancel 0.4: need 2 + 10 = 12, gap 20: rem 8, -1.5625 -> accept
        assert!(decel_ok(15.0, 10.0, 20.0, true, 0.0, &p));
        // own 0, rear 2: need 2.8 < standstill 5. gap 6: rem 1, -2 -> accept; 5.5: -4 -> reject
        assert!(decel_ok(2.0, 0.0, 6.0, false, 0.0, &p));
        assert!(!decel_ok(2.0, 0.0, 5.5, false, 0.0, &p));
        // slower rear vehicle: never rejected here
        assert!(decel_ok(9.0, 10.0, 0.5, false, 0.0, &p));
        // no rear vehicle: min(160, 30 + 50) km/h = 80 / 3.6
        assert_eq!(no_rear_assumed_speed(p.p408, p.p400, 50.0), 30.0 / 3.6 + 50.0 / 3.6);
        // front kind 1: t = -10 / -4 = 2.5 s; limit 3 accepts, limit 2 rejects
        assert!(front_time_ok(1, 3.0, 10.0, 0.0, 0.0, p.p410, 0.0));
        assert!(!front_time_ok(1, 2.0, 10.0, 0.0, 0.0, p.p410, 0.0));
    }

    #[test]
    fn bound_and_signed_gap() {
        assert_eq!(Bound::NegMax.value(), -f64::MAX);
        assert_eq!(Bound::PosMax.value(), f64::MAX);
        assert_eq!(signed_gap(0, 100.0, 40.0, 5.0), 55.0);
        assert_eq!(signed_gap(1, 100.0, 40.0, 5.0), -55.0);
    }

    #[test]
    #[should_panic(expected = "FUN_1801aa970")]
    fn signed_gap_bad_direction() {
        signed_gap(2, 0.0, 0.0, 0.0);
    }

    #[test]
    fn slow_front_block() {
        let mut s = SlowFrontInput {
            lane_delta: 1,
            d5620: false,
            gross_distance: 10.0,
            own_40: 4.0,
            front_speed: 3.0,
            own_4f8: 30.0,
            own_748: 5.0,
            front_40: 4.0,
            front_74: false,
            front_690: 1,
        };
        assert!(front_blocks_as_slow_vehicle(&s));
        s.front_speed = 5.0;
        assert!(!front_blocks_as_slow_vehicle(&s));
        s.front_speed = 3.0;
        s.gross_distance = 3.0; // 3 - 4 < 0 and not changing
        assert!(!front_blocks_as_slow_vehicle(&s));
        s.front_74 = true;
        assert!(front_blocks_as_slow_vehicle(&s));
    }

    #[test]
    #[should_panic(expected = "DoesFrontVehicleAllowLaneChange::<lambda_1>")]
    fn slow_front_bad_delta() {
        let s = SlowFrontInput {
            lane_delta: 2,
            d5620: false,
            gross_distance: 0.0,
            own_40: 0.0,
            front_speed: 0.0,
            own_4f8: 0.0,
            own_748: 0.0,
            front_40: 0.0,
            front_74: false,
            front_690: 0,
        };
        front_blocks_as_slow_vehicle(&s);
    }

    #[test]
    fn closing_rate() {
        // (12 - 10) / (30 - 10) = 0.1 < 1/5
        assert!(front_closing_rate_ok(12.0, 10.0, 30.0, 10.0, 5.0));
        assert!(!front_closing_rate_ok(12.0, 10.0, 30.0, 10.0, 20.0));
        assert!(!front_closing_rate_ok(12.0, 10.0, 10.0, 10.0, 5.0));
    }

    #[test]
    fn assumed_speed_and_decel() {
        assert_eq!(no_rear_assumed_speed(100.0, 36.0, 36.0), 20.0);
        assert_eq!(no_rear_assumed_speed(36.0, 36.0, 36.0), 10.0);
        let p = params();
        // dv 10, need 15, rem 35, 0 - 100/70 >= -3
        assert!(decel_ok(20.0, 10.0, 50.0, false, 0.0, &p));
        // rem 5: 0 - 10 < -3
        assert!(!decel_ok(20.0, 10.0, 20.0, false, 0.0, &p));
        assert!(!decel_ok(20.0, 10.0, 15.0, false, 0.0, &p));
        // changing uses +0x430: need 25 > gap 20
        assert!(!decel_ok(20.0, 10.0, 25.0, true, 0.0, &p));
        // not closing
        assert!(decel_ok(5.0, 10.0, 0.0, false, 0.0, &p));
    }

    #[test]
    fn time_check() {
        // (10 - 5) / (1 + 2) = 5/3
        assert!(front_time_ok(0, 2.0, 10.0, 5.0, 1.0, -2.0, 0.0));
        assert!(!front_time_ok(0, 1.5, 10.0, 5.0, 1.0, -2.0, 0.0));
        // floor raises t
        assert!(!front_time_ok(0, 2.0, 10.0, 5.0, 1.0, -2.0, 2.0));
        // kind 1: -10 / -2 = 5
        assert!(front_time_ok(1, 5.5, 10.0, 0.0, 0.0, -2.0, 0.0));
        assert!(!front_time_ok(1, 5.0, 10.0, 0.0, 0.0, -2.0, 0.0));
        assert!(!front_time_ok(0, 1e300, 10.0, 5.0, -2.0, -2.0, 0.0));
    }

    #[test]
    #[should_panic(expected = "invalid enum value")]
    fn time_check_bad_kind() {
        front_time_ok(2, 0.0, 0.0, 0.0, 0.0, -2.0, 0.0);
    }

    #[test]
    fn gap_accept_branches() {
        let mut i = input();
        assert!(winner_alc_gap_accept(&i));
        i.front_allows = false;
        assert!(!winner_alc_gap_accept(&i));
        i.front_allows = true;
        i.ab1c0_ok = false;
        assert!(!winner_alc_gap_accept(&i));
        i.ab1c0_ok = true;

        // non-lateral goes straight to the time check
        i.adj_front = Some(AdjFront {
            bound: Bound::Value {
                dist: 0.0,
                time_limit: 1.5,
                kind: 0,
            },
            speed: 5.0,
            accel: 1.0,
        });
        assert!(!winner_alc_gap_accept(&i));
        i.adj_front = Some(AdjFront {
            bound: Bound::PosMax,
            speed: 5.0,
            accel: 1.0,
        });
        assert!(winner_alc_gap_accept(&i));

        // lateral, no rear: assumed speed 20, gap +0xc0 = 100 -> decel ok; bound PosMax > NegMax
        i.lateral = true;
        assert!(winner_alc_gap_accept(&i));
        i.param3_bound = Bound::PosMax;
        assert!(!winner_alc_gap_accept(&i));
        i.param3_bound = Bound::NegMax;

        // lateral with a rear that closes too fast
        i.rear = Some(AdjRear {
            is_real: true,
            speed: 20.0,
            gap: 20.0,
            reach: reach_never(),
        });
        assert!(!winner_alc_gap_accept(&i));
        i.rear = Some(AdjRear {
            is_real: true,
            speed: 20.0,
            gap: 50.0,
            reach: reach_never(),
        });
        assert!(winner_alc_gap_accept(&i));
    }

    #[test]
    #[should_panic(expected = "FzWechseltSpur_WinnerALCModel::<lambda_1>")]
    fn gap_accept_wrong_model() {
        let mut i = input();
        i.lc_model = 3;
        winner_alc_gap_accept(&i);
    }

    #[test]
    #[should_panic(expected = "CanFinishLaneChange")]
    fn gap_accept_tag0_front() {
        let mut i = input();
        i.adj_front = Some(AdjFront {
            bound: Bound::NegMax,
            speed: 0.0,
            accel: 0.0,
        });
        winner_alc_gap_accept(&i);
    }

    #[test]
    fn second_lane_filter() {
        let v = |lc_dir, ac1f0| {
            Some(SecondLaneVehicle {
                is_real: true,
                lc_dir,
                ac1f0,
            })
        };
        // nobody relevant
        assert!(!should_cancel_2nd_next_lane(
            1,
            None,
            None,
            |_, _| unreachable!()
        ));
        assert!(!should_cancel_2nd_next_lane(
            1,
            v(0, false),
            v(1, false),
            |_, _| unreachable!()
        ));
        assert!(!should_cancel_2nd_next_lane(
            1,
            v(-1, true),
            None,
            |_, _| unreachable!()
        ));
        // front kept, gap rejected -> cancel
        assert!(should_cancel_2nd_next_lane(
            1,
            v(-1, false),
            v(1, false),
            |f, r| {
                assert!(f && !r);
                false
            }
        ));
        assert!(!should_cancel_2nd_next_lane(
            1,
            None,
            v(-1, false),
            |f, r| {
                assert!(!f && r);
                true
            }
        ));
    }

    #[derive(Default)]
    struct Mock {
        accept: bool,
        cancel2: bool,
        probe: Option<f64>,
        clamp: f64,
        tail: Option<TailInput>,
        calls: Vec<String>,
    }

    impl MustCancelOps for Mock {
        fn gap_accept(&mut self, f: VehRef, r: VehRef) -> bool {
            self.calls.push(format!("gap {f:?} {r:?}"));
            self.accept
        }
        fn should_cancel_2nd(&mut self, o: VehRef, f: VehRef, r: VehRef) -> bool {
            self.calls.push(format!("2nd {o:?} {f:?} {r:?}"));
            self.cancel2
        }
        fn ab0c0(&mut self, v: VehRef) -> Option<f64> {
            self.calls.push(format!("ab0c0 {v:?}"));
            if v == VehRef::Param4 && self.calls.len() > 1 {
                None
            } else {
                self.probe
            }
        }
        fn bound(&mut self, v: VehRef) -> Bound {
            self.calls.push(format!("bound {v:?}"));
            Bound::NegMax
        }
        fn ef8d0(&mut self, low: f64, high: f64, _probe: f64) -> f64 {
            self.calls
                .push(format!("ef8d0 {} {}", low == -f64::MAX, high == f64::MAX));
            self.clamp
        }
        fn tail(&mut self, v: VehRef) -> Option<TailInput> {
            self.calls.push(format!("tail {v:?}"));
            self.tail
        }
    }

    #[test]
    #[should_panic(expected = "MustCancelOngoingLaneChange_WinnerALCModel::<lambda_1>")]
    fn must_cancel_no_dir() {
        must_cancel_ongoing(0, false, false, 1.0, &mut Mock::default());
    }

    #[test]
    fn must_cancel_ac1f0_branch() {
        let mut m = Mock::default();
        assert!(!must_cancel_ongoing(1, true, false, 1.0, &mut m));
        assert!(m.calls.is_empty());

        let mut m = Mock::default();
        assert!(must_cancel_ongoing(1, true, true, 1.0, &mut m));
        assert_eq!(m.calls, ["gap Slot(0) Slot(4)"]);

        let mut m = Mock {
            accept: true,
            cancel2: true,
            ..Default::default()
        };
        assert!(must_cancel_ongoing(-1, true, true, 1.0, &mut m));
        assert_eq!(
            m.calls,
            ["gap Slot(1) Slot(5)", "2nd Param3 Slot(3) Slot(7)"]
        );
    }

    #[test]
    fn must_cancel_ongoing_branch() {
        // no probe -> 2nd-lane check; it says keep -> no cancel
        let mut m = Mock::default();
        assert!(!must_cancel_ongoing(1, false, false, 1.0, &mut m));
        assert_eq!(m.calls, ["ab0c0 Param4", "2nd Slot(1) Slot(0) Slot(4)"]);

        // probe present, clamp > probe -> skip to tail; no front -> cancel
        let mut m = Mock {
            probe: Some(1.0),
            clamp: 2.0,
            ..Default::default()
        };
        assert!(must_cancel_ongoing(-1, false, true, 1.0, &mut m));
        assert_eq!(
            m.calls,
            [
                "ab0c0 Slot(5)",
                "bound Param3",
                "ab0c0 Param4",
                "ef8d0 true true",
                "tail Param3"
            ]
        );

        // tail: safe 10 * 2 <= gap 55 -> cancel; factor 6 -> 60 > 55 -> keep
        let tail = Some(TailInput {
            direction: 0,
            other_pos: 100.0,
            own_pos: 40.0,
            offset: 5.0,
            safe_distance: 10.0,
        });
        let mut m = Mock {
            cancel2: true,
            tail,
            ..Default::default()
        };
        assert!(must_cancel_ongoing(1, false, true, 2.0, &mut m));
        let mut m = Mock {
            cancel2: true,
            tail,
            ..Default::default()
        };
        assert!(!must_cancel_ongoing(1, false, true, 6.0, &mut m));
        assert_eq!(
            m.calls,
            ["ab0c0 Slot(4)", "2nd Param3 Slot(2) Slot(6)", "tail Param3"]
        );
    }
}
