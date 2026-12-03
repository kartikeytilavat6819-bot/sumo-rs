//! Lane-change decisions recovered from the VISSIM 2027 `Simulation.dll` decompile
//! (see analysis/lane_change.md).
//!
//! Ported:
//! - `WunschSpwRichtung` @0x1801db2a0 (decision tail) with its helpers
//!   `FUN_1801d1f00` (can reach lane at offset) and `FUN_1801daff0` (finalise direction).
//! - `FUN_180387760` (platoon lane-change reserve read by `WunschSpwRichtung`).
//! - Lane-info building for `pos_limit` (2025 build, analysis/lane_info_pos_limit.md):
//!   `CVehicleLaneInfoConcretizer::Concretize` @0x1801453b0, the `AktSpurInfo` step
//!   `FUN_1801c8d70` (2027 `FUN_180211380`), and Op.dll `CLaneChangePositionDistribution`,
//!   `LaneChangeDistanceScaleFactor` @0x180042b20 and the lane-info builder @0x180041fd0.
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

/// One `CConcreteLaneInformation`: what [`concretize`] makes of a [`LaneInformation`], refined by
/// [`refine_lane_info`] along the route (`AktSpurInfo`, struktur.cpp). Layout is the 2025 one
/// (`+0`, `+8`, `+0x10`); 2027 inserts a field at `+8` and moves `pos_limit` to `+0x10`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LaneInfo {
    /// `+0x00`: latest position (link coordinate) at which the lane must be left (the emergency
    /// stop position before the connector, see [`non_connecting_lane_info`]). Bigger is better.
    pub value: f64,
    /// `+0x08` (2027 `+0x10`): position from which the vehicle wants to leave the lane
    /// (connector start minus the lane-change distance, see [`concretize`]).
    pub pos_limit: f64,
    /// `+0x10` byte (2027 `+0x18`): direction towards the connector's from-lanes
    /// (`CLaneInformation +0x29`: -1 when the lane is left of them, else 1).
    pub tie_dir: Direction,
}

/// VISSIM connector default `lnChgDist` (all 49 connectors of Project1.inpx, not per lane).
pub const DEFAULT_LN_CHG_DIST: f64 = 200.0;

/// Op.dll `CDistanceDistribution`, only what the lane-change position reads.
#[derive(Clone, Copy, Debug)]
pub struct DistanceDistribution {
    /// `QuantileFunction(p)`.
    pub quantile: fn(f64) -> f64,
    /// `GetInfimumOfMaximizingArgs()`: the largest distance of the distribution.
    pub max: f64,
}

/// Op.dll `CLaneChangePositionDistribution` (24 bytes): `+0` distribution (null = fixed value),
/// `+8` base position, `+0x10` scale.
#[derive(Clone, Copy, Debug)]
pub struct LaneChangePositionDistribution {
    pub dist: Option<DistanceDistribution>,
    pub base: f64,
    pub scale: f64,
}

impl LaneChangePositionDistribution {
    /// `CreateFromFixedValue(dist, pos, scale)` @Op 0x180056bb0: `{null, pos - dist*scale, 1.0}`.
    pub fn create_from_fixed_value(dist: f64, pos: f64, scale: f64) -> Self {
        Self { dist: None, base: pos - dist * scale, scale: 1.0 }
    }

    /// `CreateFromDistanceDistribution(d, pos, scale)` @Op 0x180056be0.
    pub fn create_from_distance_distribution(d: DistanceDistribution, pos: f64, scale: f64) -> Self {
        Self { dist: Some(d), base: pos, scale }
    }

    /// `GetPositionForPercentile(p)` @Op 0x180056d30: `base - Quantile(1 - p) * scale`, or `base`.
    pub fn get_position_for_percentile(&self, p: f64) -> f64 {
        match self.dist {
            None => self.base,
            Some(d) => self.base - (d.quantile)(1.0 - p) * self.scale,
        }
    }
}

/// Op.dll `CLaneInformation`: `+0` value, `+8` default distribution, `+0x29` direction byte.
/// shortcut: the per-vehicle-type distributions (`+0x20`, filled by Op 0x180041b70 from the
/// link's per-class `LaneChangeDistanceDistributionElements`) are not ported; Project1 has none.
#[derive(Clone, Copy, Debug)]
pub struct LaneInformation {
    pub value: f64,
    pub dist: LaneChangePositionDistribution,
    pub tie_dir: Direction,
}

/// `CVehicleLaneInfoConcretizer::Concretize` @0x1801453b0 (2025; 2027 @0x180189990).
/// `stochastic_mode` is the `std::function` (called only for a distribution), `percentile` the
/// concretizer's `+0x10`. 2025 takes the fixed position as `dist.base`; 2027 calls
/// `ComputeFixedLaneChangePosition` instead (not in the 2025 Op.dll, not decoded).
pub fn concretize(
    info: &LaneInformation,
    stochastic_mode: impl FnOnce() -> i32,
    percentile: f64,
) -> LaneInfo {
    let d = &info.dist;
    let pos_limit = if d.dist.is_none() {
        d.base
    } else {
        let p = if stochastic_mode() == 1 { 0.5 } else { percentile };
        let pos = d.get_position_for_percentile(p);
        let v = info.value - 5.0;
        if pos <= v { pos } else { v }
    };
    LaneInfo { value: info.value, pos_limit, tie_dir: info.tie_dir }
}

/// `FUN_1801c8d70` (2025; 2027 `FUN_180211380`): one `AktSpurInfo` step onto the next route
/// element. `next` is the concretized lane info of the lane the current one continues into
/// (`GetLaneIdx1BasedOnFinalLink`); `None` when there is no such lane or it exceeds the next
/// element's lane count. `carry` is param_7 (`+0x18` of the result, 0.1 from WunschSpwRichtung).
/// `dynamic` is param_8: `None` = false (WunschSpwRichtung always passes false), otherwise the
/// result of `FUN_1801c8980` (not decompiled; `Some(None)` = it reported invalid).
/// `acc_offset` is param_5, `elem_offset` the current element's `+0x18`.
/// Returns `None` where the C++ clears the valid byte (`+0x20`).
pub fn refine_lane_info(
    cur: &LaneInfo,
    carry: f64,
    dynamic: Option<Option<f64>>,
    next: Option<LaneInfo>,
    acc_offset: f64,
    elem_offset: f64,
) -> Option<(LaneInfo, f64)> {
    let carry = match dynamic {
        None => carry,
        Some(v) => v?,
    };
    let next = next?;
    let d10 = next.value - (acc_offset + elem_offset);
    if d10 < cur.value {
        let mut v = d10;
        // dVar11 = dyn; if (dyn <= d10) dVar11 = d10
        if dynamic.is_some() && !(carry <= d10) {
            v = carry;
        }
        let x = v - (next.value - next.pos_limit);
        let pos_limit = if x <= cur.pos_limit { x } else { cur.pos_limit };
        return Some((LaneInfo { value: v, pos_limit, tie_dir: next.tie_dir }, carry));
    }
    Some((*cur, carry))
}

/// Connector (`CLink`) data read by [`non_connecting_lane_info`]. Offset names UNPROVEN, but
/// their order and Project1's values (5 / 200 / false) match the `.inpx` attributes.
#[derive(Clone, Copy, Debug)]
pub struct ConnectorLaneChange {
    /// `GetFromLinkEndPointPosition()`: connector start on the from-link.
    pub from_pos: f64,
    /// `+0x128`: `emergStopDist`.
    pub emerg_stop_dist: f64,
    /// `+0x130`: `lnChgDist`.
    pub ln_chg_dist: f64,
    /// `+0x138`: `lnChgDistIsPerLn`.
    pub per_lane: bool,
    /// `+0x140`: lane-change distance distribution, `None` for a fixed distance.
    pub ln_chg_dist_distr: Option<DistanceDistribution>,
    /// `GetFirstFromLaneIndex` / `GetLastFromLaneIndex` (1-based).
    pub first_from_lane: u32,
    pub last_from_lane: u32,
    /// `GetNumLeftLanesWithNoToLanes` / `GetNumRightLanesWithNoToLanes`.
    pub num_left_no_to: u32,
    pub num_right_no_to: u32,
}

/// `LaneChangeDistanceScaleFactor(Side, CLink const&, unsigned)` @Op 0x180042b20. `left` is
/// `Side == 2` (the caller passes 2 when the lane is above the first from-lane).
pub fn lane_change_distance_scale_factor(left: bool, link: &ConnectorLaneChange, lane: u32) -> f64 {
    if !link.per_lane {
        return 1.0;
    }
    if left {
        link.num_left_no_to.wrapping_add(lane.wrapping_sub(link.last_from_lane)) as f64
    } else {
        link.first_from_lane.wrapping_add(link.num_right_no_to.wrapping_sub(lane)) as f64
    }
}

/// Op.dll 0x180041fd0 (name not recovered): `CLaneInformation` of lane `lane` of the from-link
/// that the connector does not start from. `toward` is the lane next to it on the connector
/// side; UNPROVEN that param 4 (distribution source) and the value source (`lane -/+ 1`) are
/// the same lane. Not ported: the `+0x28` flag and the `+0x2a` lane-offset word (not read by
/// `WunschSpwRichtung`), and the per-class 0x180041b70 call (see [`LaneInformation`]).
pub fn non_connecting_lane_info(
    link: &ConnectorLaneChange,
    lane: u32,
    toward: &LaneInformation,
) -> LaneInformation {
    let first = link.first_from_lane;
    let left = first < lane;
    let stagger = (lane & 1) as f64 * 2.5;
    let mut x6 = link.from_pos - link.emerg_stop_dist;
    if lane > first {
        x6 = x6 - lane.wrapping_sub(link.last_from_lane).wrapping_sub(1) as f64 * 5.0;
    } else {
        x6 = x6 - first.wrapping_add(u32::MAX.wrapping_sub(lane)) as f64 * 5.0;
    }
    x6 = x6 - stagger;
    let t = toward.value - 5.0;
    let value = if t < x6 { t } else { x6 };

    let scale = lane_change_distance_scale_factor(left, link, lane);
    let from = link.from_pos;
    let (own, mut x6) = match link.ln_chg_dist_distr {
        None => {
            let own = LaneChangePositionDistribution::create_from_fixed_value(link.ln_chg_dist, from, scale);
            (own, own.base)
        }
        Some(d) => (
            LaneChangePositionDistribution::create_from_distance_distribution(d, from, scale),
            from,
        ),
    };
    let td = &toward.dist;
    let x8 = match td.dist {
        Some(d) => td.base - d.max * td.scale,
        None => td.base,
    };
    if let Some(d) = own.dist {
        x6 = x6 - d.max * scale;
    }
    // Keep the more upstream position: the neighbour's only when it is a fixed one.
    let dist = if td.dist.is_none() && x6 > x8 { *td } else { own };
    LaneInformation { value, dist, tie_dir: if lane > first { -1 } else { 1 } }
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

    /// Uniform 0..100 m lane-change distance.
    const UNIFORM_100: DistanceDistribution = DistanceDistribution { quantile: |q| 100.0 * q, max: 100.0 };

    fn fixed_info(value: f64, base: f64) -> LaneInformation {
        LaneInformation {
            value,
            dist: LaneChangePositionDistribution { dist: None, base, scale: 1.0 },
            tie_dir: 1,
        }
    }

    #[test]
    fn concretize_fixed_takes_base() {
        // Project1 defaults: connector at 300 m, lnChgDist 200, not per lane -> base 100.
        let d = LaneChangePositionDistribution::create_from_fixed_value(200.0, 300.0, 1.0);
        assert_eq!((d.base, d.scale), (100.0, 1.0));
        let per_lane = LaneChangePositionDistribution::create_from_fixed_value(200.0, 300.0, 2.0);
        assert_eq!((per_lane.base, per_lane.scale), (-100.0, 1.0));
        let info = LaneInformation { value: 292.5, dist: d, tie_dir: -1 };
        // The stochastic callback is not called for a fixed value.
        let c = concretize(&info, || panic!("called"), 0.9);
        assert_eq!(c, LaneInfo { value: 292.5, pos_limit: 100.0, tie_dir: -1 });
    }

    #[test]
    fn concretize_distribution_percentile() {
        let d = LaneChangePositionDistribution::create_from_distance_distribution(UNIFORM_100, 300.0, 1.0);
        let info = |value| LaneInformation { value, dist: d, tie_dir: 1 };
        // mode 1 -> p 0.5 -> 300 - 50 = 250; below value - 5 = 255.
        assert_eq!(concretize(&info(260.0), || 1, 0.9).pos_limit, 250.0);
        // value 250 -> capped at 245.
        assert_eq!(concretize(&info(250.0), || 1, 0.9).pos_limit, 245.0);
        // other mode -> percentile 0.9 -> Quantile(0.1) = 10 -> 290, capped at 255.
        assert_eq!(concretize(&info(260.0), || 0, 0.9).pos_limit, 255.0);
        // percentile 0.2 -> Quantile(0.8) = 80 -> 220; scale 2 -> 140.
        assert_eq!(concretize(&info(260.0), || 0, 0.2).pos_limit, 220.0);
        let d2 = LaneChangePositionDistribution { scale: 2.0, ..d };
        let i2 = LaneInformation { value: 260.0, dist: d2, tie_dir: 1 };
        assert_eq!(concretize(&i2, || 0, 0.2).pos_limit, 140.0);
    }

    #[test]
    fn refine_takes_more_restrictive_downstream() {
        let cur = LaneInfo { value: 1000.0, pos_limit: 800.0, tie_dir: 0 };
        let next = LaneInfo { value: 400.0, pos_limit: 200.0, tie_dir: -1 };
        // 400 - (50 + 100) = 250 < 1000; pos_limit = min(800, 250 - (400 - 200)) = 50.
        let r = refine_lane_info(&cur, 0.1, None, Some(next), 50.0, 100.0);
        assert_eq!(r, Some((LaneInfo { value: 250.0, pos_limit: 50.0, tie_dir: -1 }, 0.1)));
        // own pos_limit already further upstream
        let cur30 = LaneInfo { pos_limit: 30.0, ..cur };
        assert_eq!(refine_lane_info(&cur30, 0.1, None, Some(next), 50.0, 100.0).unwrap().0.pos_limit, 30.0);
        // downstream less restrictive (1050 >= 1000): unchanged
        let far = LaneInfo { value: 1200.0, ..next };
        assert_eq!(refine_lane_info(&cur, 0.1, None, Some(far), 50.0, 100.0), Some((cur, 0.1)));
        // param_8: value = max(dyn, 250) = 300, pos_limit 100, carry = dyn
        let r = refine_lane_info(&cur, 0.1, Some(Some(300.0)), Some(next), 50.0, 100.0).unwrap();
        assert_eq!(r, (LaneInfo { value: 300.0, pos_limit: 100.0, tie_dir: -1 }, 300.0));
        let r = refine_lane_info(&cur, 0.1, Some(Some(200.0)), Some(next), 50.0, 100.0).unwrap();
        assert_eq!(r, (LaneInfo { value: 250.0, pos_limit: 50.0, tie_dir: -1 }, 200.0));
        assert_eq!(refine_lane_info(&cur, 0.1, Some(None), Some(next), 50.0, 100.0), None);
        assert_eq!(refine_lane_info(&cur, 0.1, None, None, 50.0, 100.0), None);
    }

    fn connector() -> ConnectorLaneChange {
        ConnectorLaneChange {
            from_pos: 500.0,
            emerg_stop_dist: 5.0,
            ln_chg_dist: DEFAULT_LN_CHG_DIST,
            per_lane: false,
            ln_chg_dist_distr: None,
            first_from_lane: 2,
            last_from_lane: 2,
            num_left_no_to: 0,
            num_right_no_to: 0,
        }
    }

    #[test]
    fn scale_factor_counts_lanes_when_per_lane() {
        let c = connector();
        assert_eq!(lane_change_distance_scale_factor(true, &c, 4), 1.0);
        let p = ConnectorLaneChange { per_lane: true, last_from_lane: 3, ..c };
        assert_eq!(lane_change_distance_scale_factor(true, &p, 5), 2.0); // 5 - 3 + 0
        assert_eq!(lane_change_distance_scale_factor(false, &p, 1), 1.0); // 2 + (0 - 1)
        let q = ConnectorLaneChange { num_left_no_to: 1, num_right_no_to: 2, ..p };
        assert_eq!(lane_change_distance_scale_factor(true, &q, 5), 3.0);
        assert_eq!(lane_change_distance_scale_factor(false, &q, 1), 3.0);
    }

    #[test]
    fn non_connecting_lane_project1_defaults() {
        let c = connector();
        // Lane 1, right of from-lane 2: 500 - 5 - (2 - 1 - 1)*5 - 2.5 (odd lane) = 492.5.
        let i = non_connecting_lane_info(&c, 1, &fixed_info(1000.0, 800.0));
        assert_eq!(i.value, 492.5);
        assert_eq!((i.dist.dist.is_none(), i.dist.base, i.dist.scale), (true, 300.0, 1.0));
        assert_eq!(i.tie_dir, 1);
        // neighbour's fixed position further upstream (250 < 300) wins; its value - 5 caps.
        let i = non_connecting_lane_info(&c, 1, &fixed_info(480.0, 250.0));
        assert_eq!((i.value, i.dist.base), (475.0, 250.0));
        // Lane 4, two left of it: 495 - (4 - 2 - 1)*5 = 490, even lane; per lane: 500 - 2*200.
        let p = ConnectorLaneChange { per_lane: true, ..c };
        let i = non_connecting_lane_info(&p, 4, &fixed_info(1000.0, 800.0));
        assert_eq!((i.value, i.dist.base, i.tie_dir), (490.0, 100.0, -1));
        // Chained through the concretizer: pos_limit = base.
        assert_eq!(concretize(&i, || 0, 0.5).pos_limit, 100.0);
    }

    #[test]
    fn non_connecting_lane_with_distribution() {
        let c = ConnectorLaneChange { ln_chg_dist_distr: Some(UNIFORM_100), ..connector() };
        // own {dist, 500, 1}; compare 500 - 100 = 400 with the neighbour's fixed 450: keep own.
        let i = non_connecting_lane_info(&c, 1, &fixed_info(1000.0, 450.0));
        assert_eq!((i.dist.dist.is_some(), i.dist.base, i.dist.scale), (true, 500.0, 1.0));
        // neighbour fixed at 350 < 400: take it.
        let i = non_connecting_lane_info(&c, 1, &fixed_info(1000.0, 350.0));
        assert_eq!((i.dist.dist.is_none(), i.dist.base), (true, 350.0));
        // neighbour has a distribution: always own.
        let t = LaneInformation {
            value: 1000.0,
            dist: LaneChangePositionDistribution::create_from_distance_distribution(UNIFORM_100, 0.0, 1.0),
            tie_dir: 1,
        };
        assert_eq!(non_connecting_lane_info(&c, 1, &t).dist.base, 500.0);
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
