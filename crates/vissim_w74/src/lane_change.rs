//! Lane-change decisions recovered from the VISSIM 2027 `Simulation.dll` decompile
//! (see analysis/lane_change.md).
//!
//! Ported:
//! - `WunschSpwRichtung` @0x1801db2a0 (decision tail) with its helpers
//!   `FUN_1801d1f00` (can reach lane at offset) and `FUN_1801daff0` (finalise direction).
//! - `FUN_180387760` (platoon lane-change reserve read by `WunschSpwRichtung`).
//! - `RearAdjacentVehicleReachesFrontVehicleEarlierThanRealVehicleDoes` @0x1801ab9f0
//!   (identified by its inlined assert lambdas 0x1801abca0/cc0/ce0).
//!
//! Everything the decompile computes through opaque calls (lane-info concretizer, speed
//! estimates, route lookups) is a typed input. Fields marked UNPROVEN have an inferred meaning.

/// `LaneChangeDirection`. UNPROVEN mapping: 1 = left (lane index +1), -1 = right, 0 = none.
pub type Direction = i8;

/// Per-lane restrictions for the vehicle's type (`CLane::Is*ForVehicleType`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LaneFlags {
    pub blocked: bool,
    pub no_lane_change_left: bool,
    pub no_lane_change_right: bool,
}

/// Lanes of the current `CLink`; index 0 is lane 1 (lane numbers are 1-based).
pub struct LinkLanes<'a>(pub &'a [LaneFlags]);

impl LinkLanes<'_> {
    fn num_lanes(&self) -> u32 {
        self.0.len() as u32
    }
    /// UNPROVEN: `CLink::HasLane(n)` taken as `1 <= n <= num_lanes`.
    fn has_lane(&self, n: u32) -> bool {
        n >= 1 && n <= self.num_lanes()
    }
    fn lane(&self, n: u32) -> &LaneFlags {
        &self.0[(n - 1) as usize]
    }
}

/// `FUN_1801d1f00`: may the vehicle on lane `cur` move to lane `cur + offset`?
pub fn can_reach_lane(lanes: &LinkLanes, cur: u8, offset: i32) -> bool {
    let cur = cur as u32;
    let target = (cur as i32 + offset) as u32;
    if !lanes.has_lane(target) || lanes.lane(target).blocked {
        return false;
    }
    if offset < 0 {
        if target < cur {
            let mut idx = cur;
            loop {
                let lane = lanes.lane(idx);
                idx -= 1;
                if lane.no_lane_change_right {
                    return false;
                }
                if idx <= target {
                    return true;
                }
            }
        }
    } else if offset > 0 {
        for u in cur..target {
            if lanes.lane(u).no_lane_change_left {
                return false;
            }
        }
    }
    true
}

/// `FUN_1801daff0`: turn a wished direction into the final one, respecting restrictions.
/// `left_bad` / `right_bad` are WunschSpwRichtung's out-flags (param_3 / param_4).
pub fn finalize_direction(
    lanes: &LinkLanes,
    cur: u8,
    dir: Direction,
    left_bad: bool,
    right_bad: bool,
) -> Direction {
    let c = cur as u32;
    if lanes.has_lane(c) && !lanes.lane(c).blocked {
        if dir != 1 {
            if dir != -1 {
                return dir;
            }
            if cur < 2 {
                return -1; // faithful: no right lane check here
            }
            return if can_reach_lane(lanes, cur, -1) {
                -1
            } else {
                0
            };
        }
        let up = c + 1;
        if lanes.num_lanes() < up {
            return 1; // faithful: no left lane check here
        }
        if !lanes.has_lane(up) || lanes.lane(up).blocked {
            return 0;
        }
        for u in c..up {
            if lanes.lane(u).no_lane_change_left {
                return 0;
            }
        }
        return 1;
    }
    // Current lane missing or blocked: nearest reachable lane on each side.
    let mut left_lane = 0u32;
    let mut i = 1u32;
    while lanes.num_lanes() >= c + i {
        if can_reach_lane(lanes, cur, i as i32) {
            left_lane = c + i;
            break;
        }
        i += 1;
    }
    let mut right_lane = 0u32;
    if cur != 1 {
        let mut j: i32 = -1;
        loop {
            if can_reach_lane(lanes, cur, j) {
                right_lane = (c as i32 + j) as u32;
                break;
            }
            j -= 1;
            if j + c as i32 == 0 {
                break;
            }
        }
    }
    if left_lane == 0 {
        return if right_lane != 0 { -1 } else { 0 };
    }
    if right_lane == 0 {
        return 1;
    }
    if dir != 0 {
        return dir;
    }
    if !left_bad {
        if right_bad {
            return 1;
        }
    } else if !right_bad {
        return -1;
    }
    if (left_lane - c) < (c - right_lane) {
        1
    } else {
        -1
    }
}

/// One `CConcreteLaneInformation`-like result of the lane-info concretizer (vtable call on
/// vehicle `+0x9c8`, refined by `FUN_180211380` along the route). Computing it is NOT ported.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LaneInfo {
    /// `+0x00`. UNPROVEN: lane quality / reachable distance on this lane (bigger is better).
    pub value: f64,
    /// `+0x10`. UNPROVEN: position after which the lane must be left / decision position.
    pub pos_limit: f64,
    /// `+0x18` byte. UNPROVEN: tie-break direction (only read from the current lane).
    pub tie_dir: Direction,
}

/// Inputs of `WunschSpwRichtung(TEchtesFahrzeug&, bool, bool*, bool*)`.
pub struct WunschInput<'a> {
    /// `+0x0a` byte: current lane, 1-based. (analysis/lane_change.md says `+0x50`; the
    /// decompile reads `param_1[10]`.)
    pub lane: u8,
    /// Lanes of `**(veh+0x20)+0x18` (`CLink`).
    pub lanes: LinkLanes<'a>,
    /// `+0x688`: `Some(target lane)` when its high byte (ongoing LC) is non-zero.
    pub ongoing_lc_target: Option<u32>,
    /// `+0x10`: longitudinal position.
    pub pos: f64,
    /// `IsOnRoute(pos, param_2) || veh+0x708 != 0`.
    pub on_route: bool,
    /// `CExtendedLinkSequenceElement::IsDwellingElement` of the current route element.
    pub dwelling: bool,
    /// Concretized lane info for the current lane, lane+1 (if it exists), lane-1 (if lane > 1).
    pub cur: LaneInfo,
    pub left: LaneInfo,
    pub right: LaneInfo,
    /// `FUN_180387760(veh, !param_2)`: see [`reserve`]. 0 unless the vehicle follows in a platoon.
    pub reserve: f64,
    /// param_3 / param_4 non-null (caller wants the out-flags).
    pub want_left_flag: bool,
    pub want_right_flag: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WunschOutput {
    pub dir: Direction,
    /// `*param_3` / `*param_4`; false when not requested. UNPROVEN: "left/right lane is worse".
    pub left_bad: bool,
    pub right_bad: bool,
}

/// `WunschSpwRichtung` @0x1801db2a0: the desired lane-change direction.
pub fn wunsch_spw_richtung(v: &WunschInput) -> WunschOutput {
    let out = |dir, l: bool, r: bool| WunschOutput {
        dir,
        left_bad: v.want_left_flag && l,
        right_bad: v.want_right_flag && r,
    };
    let num = v.lanes.num_lanes();
    let mut left_bad = false;
    if v.want_left_flag && (v.lane as u32) < num {
        left_bad = !can_reach_lane(&v.lanes, v.lane, 1);
    }
    let mut right_bad = false;
    if v.want_right_flag && v.lane > 1 {
        right_bad = !can_reach_lane(&v.lanes, v.lane, -1);
    }
    if let Some(target) = v.ongoing_lc_target {
        let lane = v.lane as u32;
        let dir = if lane < target {
            1
        } else if target < lane {
            -1
        } else {
            left_bad = true;
            right_bad = true;
            0
        };
        return out(dir, left_bad, right_bad);
    }
    let mut dir: Direction = 0;
    if v.on_route {
        if v.dwelling {
            return out(0, false, false);
        }
        let pos = v.pos;
        let mut want_left = false;
        if (v.lane as u32) < num {
            if v.left.value <= v.cur.value {
                if v.left.value < v.cur.value && v.left.pos_limit < pos {
                    left_bad = true;
                }
            } else if v.cur.pos_limit - v.reserve < pos {
                want_left = true;
            }
        }
        let mut want_right = false;
        if v.lane > 1 {
            if v.right.value <= v.cur.value {
                if v.right.value < v.cur.value && v.right.pos_limit < pos {
                    right_bad = true;
                }
            } else if v.cur.pos_limit - v.reserve < pos {
                want_right = true;
            }
        }
        dir = if want_left {
            if want_right {
                let mut l = v.left.value;
                if finalize_direction(&v.lanes, v.lane, 1, left_bad, right_bad) != 1 {
                    l = f64::MIN; // 0xffefffffffffffff
                }
                let mut r = v.right.value;
                if finalize_direction(&v.lanes, v.lane, -1, left_bad, right_bad) != -1 {
                    r = f64::MIN;
                }
                if r <= l {
                    if r < l { 1 } else { v.cur.tie_dir }
                } else {
                    -1
                }
            } else {
                1
            }
        } else if want_right {
            -1
        } else {
            0
        };
    }
    out(
        finalize_direction(&v.lanes, v.lane, dir, left_bad, right_bad),
        left_bad,
        right_bad,
    )
}

/// The member ahead in the platoon (vehicle of the previous 40-byte entry). [`reserve`] needs
/// all five checks to pass. Only `+0x20` (lane) and `+0x40` have known meanings.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlatoonFront {
    /// `+0x148` byte, must be 0.
    pub b148: bool,
    /// `+0x20` (`CLane*` list) non-null.
    pub has_lane: bool,
    /// `+0x149` byte, must be 0.
    pub b149: bool,
    /// `+0x30` non-null.
    pub has_30: bool,
    /// `+0x38` (i32), must be non-zero.
    pub i38: i32,
    /// `+0x40`. UNPROVEN: vehicle length. `FUN_180387bf0` subtracts it and the reserve adds it back.
    pub length: f64,
}

/// Inputs of `FUN_180387760(veh, param_2)`.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReserveInput {
    /// `+0x14c`: platooning state. `PlatoonCreationConditions::*PlatooningState*` @0x180387290
    /// and @0x1803872b0 read it. Only states 2..=4 give a reserve.
    pub platoon_state: u8,
    /// Own index in the member vector of the platoon `*(veh+0x9b0)` (40-byte entries `+8..+0x10`).
    /// `None` = not found, `Some(0)` = first member. Both give 0.
    pub index: Option<usize>,
    pub front: PlatoonFront,
    /// Own entry `+8`. UNPROVEN: current gap to the member ahead.
    pub entry_gap: f64,
    /// Result of the car-following model's vtable `+0x10` call (`*(behaviour+0x488)+8`) inside
    /// `FUN_180387bf0`. It is built with `GetActiveSafetyDistFactorLaneChg` (Network.dll 0x180098690:
    /// behaviour `+0xc8` unless the model at `+0x30` is 4 (ACC), then 1.0) and the flag
    /// `param_2 != 1`. UNPROVEN: lane-change safety distance to `front`.
    pub safety_distance: f64,
    /// `+0x190`. UNPROVEN: braking deceleration (< 0).
    pub decel: f64,
    /// `+0xd8`: speed.
    pub speed: f64,
}

/// `FUN_180387760` @0x180387760: the distance that `WunschSpwRichtung` moves the lane-change
/// point forward (`pos_limit - reserve < pos`). It is non-zero only for a platoon follower whose
/// gap is short of its lane-change safety distance. In that case it is the excess-braking
/// distance `b/2 t² + v t`, with `t = sqrt(2 excess / -b)`. `param_2` is only passed to
/// `FUN_180387b90` (edx is untouched until that call), so it is folded into `safety_distance`.
pub fn reserve(i: &ReserveInput) -> f64 {
    // (byte)(state - 2) < 3
    if 3 <= i.platoon_state.wrapping_sub(2) {
        return 0.0;
    }
    if matches!(i.index, None | Some(0)) {
        return 0.0;
    }
    let f = &i.front;
    if f.b148 || !f.has_lane || f.b149 || !f.has_30 || f.i38 == 0 {
        return 0.0;
    }
    // FUN_180387b90 -> FUN_180387bf0 tail: `dVar1 - *(front + 0x40)`
    let b90 = i.safety_distance - f.length;
    let excess = (b90 + f.length) - i.entry_gap;
    // comisd/jbe: NaN also gives 0
    if !(0.0 < excess) {
        return 0.0;
    }
    // sqrt of a negative (decel >= 0) is NaN, which the maxsd below turns into 0.
    let t = ((excess + excess) / -i.decel).sqrt();
    let r = i.decel * 0.5 * t * t + t * i.speed;
    // maxsd r, 0
    if r > 0.0 { r } else { 0.0 }
}

/// Inputs of `RearAdjacentVehicleReachesFrontVehicleEarlierThanRealVehicleDoes` @0x1801ab9f0.
#[derive(Clone, Copy, Debug)]
pub struct RearReachInput {
    /// Real vehicle `+0xd8`. UNPROVEN: current speed.
    pub own_speed: f64,
    /// `FUN_180119c30(veh, rear, 1.0)`. UNPROVEN: speed the real vehicle can reach.
    pub reachable_speed: f64,
    /// Speed estimate (`CSpeedEstimate`) of the front vehicle (`Vordermann`, param_4).
    pub front_speed: f64,
    /// Speed estimate of the rear adjacent vehicle (param_3).
    pub rear_speed: f64,
    /// Driving behaviour `+0x358`, asserted > 0. UNPROVEN: acceleration.
    pub accel: f64,
    /// `FUN_1801aaa30(veh, rear)`. UNPROVEN: distance term.
    pub dist_a: f64,
    /// `FUN_1801aada0(veh, behaviour, rear)`. UNPROVEN: distance term subtracted from `dist_a`.
    pub dist_b: f64,
    /// `ComputeGrossDistance(veh, front)`.
    pub gross_distance: f64,
}

/// Panics where VISSIM raises `critical_assert` (lambdas 1..3 of the C++ function).
pub fn rear_adjacent_reaches_front_earlier(i: &RearReachInput) -> bool {
    let v = i.own_speed;
    let vmax = i.reachable_speed;
    let vf = i.front_speed;
    let vr = i.rear_speed;
    if vf.abs() <= vr.abs() {
        return false;
    }
    let a = i.accel;
    assert!(
        a > 0.0,
        "RearAdjacentVehicleReachesFrontVehicleEarlierThanRealVehicleDoes::<lambda_1>"
    );
    let mut d = i.dist_a - i.dist_b;
    if d <= 0.0 {
        return false;
    }
    let t_acc;
    let mut cruise = true;
    if vmax.abs() <= v.abs() {
        t_acc = 0.0;
    } else {
        let t5 = (vmax.abs() - v.abs()) / a;
        let d4 = v.abs() - vr.abs();
        let s = ((a + a) * d + d4 * d4).sqrt();
        let t14 = (s - d4) / a;
        t_acc = if t5 <= t14 { t5 } else { t14 };
        if t5 < t14 {
            d = d - (a * 0.5 * t_acc * t_acc + d4 * t_acc);
            assert!(
                !(d < 0.0),
                "RearAdjacentVehicleReachesFrontVehicleEarlierThanRealVehicleDoes::<lambda_2>"
            );
        } else {
            d = 0.0;
            cruise = false;
        }
    }
    if cruise {
        let vm = if vmax.abs() <= v.abs() { v } else { vmax };
        assert!(
            !(vm.abs() < vr.abs() || vm.abs() == vr.abs()),
            "RearAdjacentVehicleReachesFrontVehicleEarlierThanRealVehicleDoes::<lambda_3>"
        );
        d = d / (vm.abs() - vr.abs());
    }
    let gap = (i.gross_distance + i.dist_a) - i.dist_b;
    gap <= 0.0 || gap / (vf.abs() - vr.abs()) < d + t_acc
}

#[cfg(test)]
mod tests {
    use super::*;

    const FREE: LaneFlags = LaneFlags {
        blocked: false,
        no_lane_change_left: false,
        no_lane_change_right: false,
    };

    #[test]
    fn reach_lane_respects_restrictions() {
        let mut l = [FREE; 3];
        assert!(can_reach_lane(&LinkLanes(&l), 2, 1));
        assert!(can_reach_lane(&LinkLanes(&l), 3, -2));
        assert!(!can_reach_lane(&LinkLanes(&l), 3, 1)); // no lane 4
        l[1].no_lane_change_left = true; // lane 2
        assert!(!can_reach_lane(&LinkLanes(&l), 2, 1));
        assert!(can_reach_lane(&LinkLanes(&l), 1, 1)); // only lane 1 checked for 1->2
        l[1].no_lane_change_right = true;
        assert!(!can_reach_lane(&LinkLanes(&l), 3, -2)); // lane 2 crossed
        assert!(can_reach_lane(&LinkLanes(&l), 3, -1));
        l[0].blocked = true;
        assert!(!can_reach_lane(&LinkLanes(&l), 2, -1));
    }

    #[test]
    fn finalize_on_blocked_lane_picks_nearest() {
        let mut l = [FREE; 4];
        l[1].blocked = true; // lane 2: left neighbour 3 (1 away), right neighbour 1 (1 away)
        let ll = LinkLanes(&l);
        assert_eq!(finalize_direction(&ll, 2, 0, false, false), -1); // tie -> right
        assert_eq!(finalize_direction(&ll, 2, 0, true, false), -1);
        assert_eq!(finalize_direction(&ll, 2, 0, false, true), 1);
        assert_eq!(finalize_direction(&ll, 2, 1, false, false), 1);
        l[2].blocked = true; // now left nearest is lane 4 (2 away)
        assert_eq!(finalize_direction(&LinkLanes(&l), 2, 0, true, true), -1);
        assert_eq!(
            finalize_direction(&LinkLanes(&[FREE, FREE]), 1, 1, false, false),
            1
        );
        assert_eq!(
            finalize_direction(&LinkLanes(&[FREE]), 1, -1, false, false),
            -1
        ); // faithful quirk
    }

    fn input<'a>(lanes: &'a [LaneFlags]) -> WunschInput<'a> {
        WunschInput {
            lane: 2,
            lanes: LinkLanes(lanes),
            ongoing_lc_target: None,
            pos: 60.0,
            on_route: true,
            dwelling: false,
            cur: LaneInfo {
                value: 100.0,
                pos_limit: 50.0,
                tie_dir: 1,
            },
            left: LaneInfo {
                value: 200.0,
                pos_limit: 0.0,
                tie_dir: 0,
            },
            right: LaneInfo {
                value: 50.0,
                pos_limit: 10.0,
                tie_dir: 0,
            },
            reserve: 0.0,
            want_left_flag: true,
            want_right_flag: true,
        }
    }

    #[test]
    fn wunsch_decisions() {
        let l = [FREE; 3];
        let mut v = input(&l);
        assert_eq!(
            wunsch_spw_richtung(&v),
            WunschOutput {
                dir: 1,
                left_bad: false,
                right_bad: true
            }
        );
        v.reserve = 20.0; // 50 - 20 < 60 still
        assert_eq!(wunsch_spw_richtung(&v).dir, 1);
        v.reserve = -20.0; // 70 >= 60: not yet
        assert_eq!(wunsch_spw_richtung(&v).dir, 0);
        v.reserve = 0.0;
        v.right.value = 300.0;
        assert_eq!(
            wunsch_spw_richtung(&v),
            WunschOutput {
                dir: -1,
                left_bad: false,
                right_bad: false
            }
        );
        v.right.value = 200.0;
        assert_eq!(wunsch_spw_richtung(&v).dir, 1); // tie -> cur.tie_dir
        v.cur.tie_dir = -1;
        assert_eq!(wunsch_spw_richtung(&v).dir, -1);
        v.on_route = false;
        assert_eq!(wunsch_spw_richtung(&v).dir, 0);
        v.on_route = true;
        v.dwelling = true;
        assert_eq!(
            wunsch_spw_richtung(&v),
            WunschOutput {
                dir: 0,
                left_bad: false,
                right_bad: false
            }
        );
        v.dwelling = false;
        v.ongoing_lc_target = Some(2);
        assert_eq!(
            wunsch_spw_richtung(&v),
            WunschOutput {
                dir: 0,
                left_bad: true,
                right_bad: true
            }
        );
        v.ongoing_lc_target = Some(1);
        assert_eq!(wunsch_spw_richtung(&v).dir, -1);
    }

    #[test]
    fn wunsch_both_sides_but_left_forbidden() {
        let mut l = [FREE; 3];
        l[1].no_lane_change_left = true;
        let mut v = input(&l);
        v.right.value = 150.0; // both want; left value 200 but left finalises to 0 -> -DBL_MAX
        assert_eq!(
            wunsch_spw_richtung(&v),
            WunschOutput {
                dir: -1,
                left_bad: true,
                right_bad: false
            }
        );
    }

    fn rear() -> RearReachInput {
        RearReachInput {
            own_speed: 10.0,
            reachable_speed: 20.0,
            front_speed: 15.0,
            rear_speed: 12.0,
            accel: 2.0,
            dist_a: 30.0,
            dist_b: 10.0,
            gross_distance: 5.0,
        }
    }

    #[test]
    fn rear_reach_accelerate_then_cruise() {
        // t_acc = 5, residual d = 20 - (25 - 10) = 5, cruise 5/8 -> 5.625; gap 25/3 = 8.33.
        assert!(!rear_adjacent_reaches_front_earlier(&rear()));
        // gap 10/3 = 3.33 < 5.625
        assert!(rear_adjacent_reaches_front_earlier(&RearReachInput {
            gross_distance: -10.0,
            ..rear()
        }));
        assert!(rear_adjacent_reaches_front_earlier(&RearReachInput {
            gross_distance: -20.0,
            ..rear()
        }));
    }

    #[test]
    fn rear_reach_early_exits_and_short_accel() {
        assert!(!rear_adjacent_reaches_front_earlier(&RearReachInput {
            front_speed: 12.0,
            ..rear()
        }));
        assert!(!rear_adjacent_reaches_front_earlier(&RearReachInput {
            dist_b: 30.0,
            ..rear()
        }));
        // rear 0: d4 = 10, d = 20, t14 = (sqrt(180) - 10) / 2 = 1.708 < t5 = 5 -> total 1.708;
        // gap 25 / 15 = 1.667 < 1.708
        let i = RearReachInput {
            rear_speed: 0.0,
            ..rear()
        };
        assert!(rear_adjacent_reaches_front_earlier(&i));
        assert!(!rear_adjacent_reaches_front_earlier(&RearReachInput {
            gross_distance: 6.0,
            ..i
        }));
    }

    fn follower() -> ReserveInput {
        ReserveInput {
            platoon_state: 2,
            index: Some(1),
            front: PlatoonFront {
                b148: false,
                has_lane: true,
                b149: false,
                has_30: true,
                i38: 1,
                length: 4.5,
            },
            entry_gap: 12.0,
            safety_distance: 21.0,
            decel: -2.0,
            speed: 10.0,
        }
    }

    #[test]
    fn reserve_platoon_follower() {
        // excess = (21 - 4.5 + 4.5) - 12 = 9, t = sqrt(18 / 2) = 3, -2*0.5*9 + 3*10 = 21
        assert_eq!(reserve(&follower()), 21.0);
        // state 4, v = 5: -9 + 15 = 6
        let i = ReserveInput { platoon_state: 4, speed: 5.0, ..follower() };
        assert_eq!(reserve(&i), 6.0);
        // v = 2: -9 + 6 < 0 -> 0
        assert_eq!(reserve(&ReserveInput { speed: 2.0, ..follower() }), 0.0);
        // gap 25 >= safety distance 21: no excess
        assert_eq!(reserve(&ReserveInput { entry_gap: 25.0, ..follower() }), 0.0);
        // decel 0: 18 / -0 = -inf, sqrt -> NaN, maxsd -> 0
        assert_eq!(reserve(&ReserveInput { decel: 0.0, ..follower() }), 0.0);
    }

    #[test]
    fn reserve_zero_outside_platoon() {
        for s in [0u8, 1, 5, 255] {
            assert_eq!(reserve(&ReserveInput { platoon_state: s, ..follower() }), 0.0);
        }
        assert_eq!(reserve(&ReserveInput { index: Some(0), ..follower() }), 0.0); // first member
        assert_eq!(reserve(&ReserveInput { index: None, ..follower() }), 0.0);
        let f = follower().front;
        for front in [
            PlatoonFront { b148: true, ..f },
            PlatoonFront { has_lane: false, ..f },
            PlatoonFront { b149: true, ..f },
            PlatoonFront { has_30: false, ..f },
            PlatoonFront { i38: 0, ..f },
        ] {
            assert_eq!(reserve(&ReserveInput { front, ..follower() }), 0.0);
        }
    }

    #[test]
    #[should_panic(expected = "lambda_1")]
    fn rear_reach_asserts_positive_accel() {
        rear_adjacent_reaches_front_earlier(&RearReachInput {
            accel: 0.0,
            ..rear()
        });
    }
}
