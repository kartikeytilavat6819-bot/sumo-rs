//! Typed adapters from SUMO-like inputs into the translated W74 decision modules.
//!
//! Adds no behaviour: SUMO-shaped data (0-based lanes counted from the right, positive
//! decelerations, link ids, seconds) is converted into the decompile-shaped inputs and the
//! existing entry points are called ([`crate::full_model::decide`] for longitudinal,
//! lane-change, priority and signal; [`crate::conflict_gap`] / [`crate::conflict_handlers`]
//! for conflict areas; [`crate::lane_change_gap`] for gap acceptance).
//!
//! Objects SUMO has no counterpart for (unported VISSIM functions) are reached only through
//! the [`SumoEnv`] trait.

use std::cell::{Cell, RefCell};

use crate::acceleration_builder::{OtherVehicle, SubjectVehicle};
use crate::conflict_gap::{
    CheckGapInput, ConflictAreaResult, CrossingInput, CrossingState, LaneConflictType,
    check_conflict_area_gap, handle_crossing,
};
use crate::conflict_handlers::{
    ConflictResult, CrossingRowInput, MergingInput, State5Input, handle_branching,
    handle_crossing_state5, handle_crossing_with_right_of_way, handle_merging,
};
use crate::full_model::{Decision, Network, Request, decide};
use crate::lane_change::{
    DEFAULT_LN_CHG_DIST, Direction, LaneChangePositionDistribution, LaneFlags, LaneInfo,
    LaneInformation, LinkLanes, WunschInput, WunschOutput, concretize,
};
use crate::lane_change_gap::{GapAcceptInput, winner_alc_gap_accept};
use crate::priority_real::{ConflictMarker, MarkerItem, PriorityRuleInput};
use crate::signal_controller::TwoStageController;
use crate::signal_real::State;
use crate::step::{StepInputs, StepOutput};

/// Callbacks for objects that are not available on the SUMO side.
/// [`Network`] supplies the longitudinal fallback and the per-item conflict-marker gap eval.
pub trait SumoEnv: Network {
    /// `FUN_18004a880`: merging, own side has right of way.
    fn merging_has_right_of_way(&mut self) -> bool;
    /// `FUN_18004a040`: merging, yield decision.
    fn merging_yield(&mut self) -> bool;
    /// `FUN_18004d370`: crossing state-5 kind 0.
    fn crossing_state5_case0(&mut self) -> ConflictResult;
    /// `FUN_18004dc90`: crossing state-5 kind 3 gap suppression.
    fn crossing_state5_dc90(&mut self) -> bool;
    /// Winner ALC gap-acceptance input for a wished direction; `None` skips the check.
    /// Must have `lc_model == 4` (asserted by [`winner_alc_gap_accept`]).
    fn gap_accept_input(&mut self, dir: Direction) -> Option<GapAcceptInput>;
}

/// SUMO vehicle (MSVehicle + MSVehicleType) fields the adapters read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SumoVehicle {
    /// `getPositionOnLane()`. ASSUMPTION: maps to W74 `route_coord` (+0xd8).
    pub pos: f64,
    /// `getCarFollowModel().getMaxDecel()` (positive); becomes `min_acceleration = -decel`.
    pub decel: f64,
    /// `getEmergencyDecel()` (positive), passed unchanged as W74 clamp bound.
    pub emergency_decel: f64,
    /// `getMaxAccel()`.
    pub accel: f64,
    /// 0-based lane index (`getLaneIndex()`), 0 = rightmost.
    pub lane_index: u8,
}

/// SUMO leader (`getLeader()`): the W74 "other vehicle".
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SumoLeader {
    /// Position projected on the follower's lane coordinate.
    pub pos: f64,
    pub speed: f64,
    /// W74 vehicle type code (+0x08); no SUMO equivalent, caller maps its vClass.
    pub vehicle_type: i8,
}

/// Per-vehicle W74 model state SUMO has no field for (kept like `MSCFModel::VehicleVariables`).
pub struct W74Driver<F> {
    pub behavior_flag: bool,
    pub vehicle_params: (f64, f64),
    pub state: [f64; 7],
    pub value_callback: F,
    pub callback_context: f64,
    pub direction_flag: i8,
    /// Global `ZS`.
    pub zs: f64,
    pub recovery_flag: bool,
}

/// One SUMO lane of the current edge, for lane-change restrictions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SumoLane {
    /// `allowsVehicleClass(vclass)`.
    pub allowed: bool,
    /// `allowsChangingLeft(vclass)` / `allowsChangingRight(vclass)`.
    pub change_left: bool,
    pub change_right: bool,
    /// `LaneQ::length` (bigger is better). ASSUMPTION: maps to `LaneInfo::value`.
    pub best_length: f64,
    /// Position after which W74 wants to leave this lane (`LaneInfo::pos_limit`); see
    /// [`sumo_pos_limit`].
    pub leave_by: f64,
}

/// `LaneInfo::pos_limit` of a SUMO lane whose `LaneQ::length` is `length`: the fixed
/// lane-change position Op.dll 0x180041fd0 builds with Project1's connector defaults
/// (`lnChgDist` 200 m, not per lane, so scale 1), concretized like VISSIM (`dist.base`).
/// UNPROVEN mapping: `length` stands for `GetFromLinkEndPointPosition` of the connector the
/// lane ends at, in the same coordinate as the vehicle position (both from the lane start).
pub fn sumo_pos_limit(length: f64) -> f64 {
    let dist = LaneChangePositionDistribution::create_from_fixed_value(DEFAULT_LN_CHG_DIST, length, 1.0);
    concretize(&LaneInformation { value: length, dist, tie_dir: 0 }, || 0, 0.0).pos_limit
}

/// Lane-change request in SUMO terms.
pub struct SumoLaneChange<'a> {
    /// Lanes of the current edge, index 0 = rightmost (SUMO order).
    pub lanes: &'a [SumoLane],
    /// Ongoing manoeuvre target as SUMO 0-based lane index.
    pub ongoing_target: Option<u8>,
    pub on_route: bool,
    /// Stopped at a stop (`isStopped()`).
    pub dwelling: bool,
    /// Tie-break direction when both sides are equally good (+1 left, -1 right).
    pub tie_dir: Direction,
    pub reserve: f64,
    pub want_left_flag: bool,
    pub want_right_flag: bool,
}

/// One foe link at a junction; each approaching foe becomes one marker item.
#[derive(Clone, Debug, PartialEq)]
pub struct SumoFoeLink {
    /// Compared with `GapEval::gap_b` (marker +0xf0).
    pub threshold_b: f64,
    /// Compared with `GapEval::gap_a` (marker +0xf8).
    pub threshold_a: f64,
    /// Marker context passed to the gap eval (e.g. the foe link's numerical id).
    pub link_key: u64,
    /// Numerical ids of approaching foe vehicles.
    pub approaching: Vec<u64>,
}

/// Junction priority request.
pub struct SumoPriority<'a> {
    pub rule: PriorityRuleInput,
    pub foes: &'a [SumoFoeLink],
}

/// Conflict-area kind with the data its handler reads.
pub enum SumoConflictKind {
    Crossing {
        state: CrossingState,
        own_vehicle_f64_0x40: f64,
        f64_0x18: f64,
        right_of_way: CrossingRowInput,
        state5_kind: i32,
    },
    Merging(MergingInput),
    Branching,
}

/// Conflict area between the own link and a foe vehicle's link (SUMO link numerical ids).
pub struct SumoConflict {
    pub kind: SumoConflictKind,
    pub foe_vehicle_link: usize,
    pub links: [usize; 2],
    pub link_keys: [u64; 2],
    pub own_key: u64,
}

/// Everything one adapter call decides on. Absent parts are skipped.
pub struct SumoStepInput<'a, F> {
    pub vehicle: SumoVehicle,
    pub leader: SumoLeader,
    pub driver: W74Driver<F>,
    /// `MSLane::getVehicleMaxSpeed(veh)`.
    pub speed_limit: f64,
    pub lane_change: Option<SumoLaneChange<'a>>,
    pub priority: Option<SumoPriority<'a>>,
    pub conflict: Option<SumoConflict>,
    pub signal: Option<&'a mut TwoStageController>,
    /// SUMO time in seconds (`STEPS2TIME(currentTime)`).
    pub sim_time: f64,
}

/// Lane-change outcome in SUMO terms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SumoLaneChangeDecision {
    pub wish: WunschOutput,
    /// `None` when no direction was wished or the env gave no gap-acceptance input.
    pub gap_accepted: Option<bool>,
    /// SUMO target lane index (`None` when staying or the gap was rejected).
    pub target_lane: Option<u8>,
}

/// Result of [`decide_sumo_step`].
#[derive(Clone, Debug, PartialEq)]
pub struct SumoDecision {
    pub longitudinal: StepOutput,
    pub lane_change: Option<SumoLaneChangeDecision>,
    /// `true` when any foe item blocked (see [`crate::priority_real::handle_priority_tree`]).
    pub priority_blocked: Option<bool>,
    pub conflict: Option<Result<ConflictResult, &'static str>>,
    pub conflict_diagnostics: Vec<String>,
    /// `(default.next, calling.next)` after the update.
    pub signal: Option<(State, State)>,
}

pub fn subject_vehicle(v: &SumoVehicle, direction_flag: i8) -> SubjectVehicle {
    SubjectVehicle {
        route_coord: v.pos,
        min_acceleration: -v.decel,
        direction_flag,
    }
}

pub fn other_vehicle(l: &SumoLeader) -> OtherVehicle {
    OtherVehicle {
        vehicle_type: l.vehicle_type,
        route_coord: l.pos,
        speed: l.speed,
    }
}

pub fn step_inputs<F>(
    v: &SumoVehicle,
    l: &SumoLeader,
    d: W74Driver<F>,
    speed_limit: f64,
) -> StepInputs<F> {
    StepInputs {
        behavior_flag: d.behavior_flag,
        vehicle_params: d.vehicle_params,
        state: d.state,
        value_callback: d.value_callback,
        callback_context: d.callback_context,
        subject: subject_vehicle(v, d.direction_flag),
        other: other_vehicle(l),
        speed_limit,
        zs: d.zs,
        recovery_flag: d.recovery_flag,
        emergency_decel: v.emergency_decel,
        max_accel: v.accel,
        code01: None,
    }
}

/// SUMO lane -> W74 restriction flags.
pub fn lane_flags(lanes: &[SumoLane]) -> Vec<LaneFlags> {
    lanes
        .iter()
        .map(|l| LaneFlags {
            blocked: !l.allowed,
            no_lane_change_left: !l.change_left,
            no_lane_change_right: !l.change_right,
        })
        .collect()
}

fn lane_info(lanes: &[SumoLane], idx: Option<usize>, tie_dir: Direction) -> LaneInfo {
    // Missing neighbours are never read by `wunsch_spw_richtung` (guarded by lane bounds).
    idx.and_then(|i| lanes.get(i))
        .map(|l| LaneInfo {
            value: l.best_length,
            pos_limit: l.leave_by,
            tie_dir,
        })
        .unwrap_or_default()
}

/// Build `WunschInput` (1-based VISSIM lanes = SUMO index + 1; +1 = left in both).
pub fn wunsch_input<'a>(
    v: &SumoVehicle,
    lc: &SumoLaneChange<'_>,
    flags: &'a [LaneFlags],
) -> WunschInput<'a> {
    let i = v.lane_index as usize;
    WunschInput {
        lane: v.lane_index + 1,
        lanes: LinkLanes(flags),
        ongoing_lc_target: lc.ongoing_target.map(|t| t as u32 + 1),
        pos: v.pos,
        on_route: lc.on_route,
        dwelling: lc.dwelling,
        cur: lane_info(lc.lanes, Some(i), lc.tie_dir),
        left: lane_info(lc.lanes, Some(i + 1), 0),
        right: lane_info(lc.lanes, i.checked_sub(1), 0),
        reserve: lc.reserve,
        want_left_flag: lc.want_left_flag,
        want_right_flag: lc.want_right_flag,
    }
}

/// Foe links -> conflict markers (item key = foe vehicle id; outputs start at 0).
pub fn conflict_markers(foes: &[SumoFoeLink]) -> Vec<ConflictMarker> {
    foes.iter()
        .map(|f| ConflictMarker {
            threshold_f0: f.threshold_b,
            threshold_f8: f.threshold_a,
            context: f.link_key,
            items: f
                .approaching
                .iter()
                .map(|&key| MarkerItem {
                    key,
                    value_08: 0,
                    value_10: 0,
                })
                .collect(),
        })
        .collect()
}

fn to_area(r: ConflictResult) -> ConflictAreaResult {
    ConflictAreaResult {
        may_proceed: r.flag,
        flag_0x10: r.gap_0x08.is_some(),
        gap: r.gap_0x18,
    }
}

fn from_area(r: ConflictAreaResult) -> ConflictResult {
    ConflictResult {
        flag: r.may_proceed,
        gap_0x08: None,
        gap_0x18: r.gap,
    }
}

/// Route a conflict through `CheckConflictAreaGap` into the matching handler.
/// Err = C++ fatal path (link mismatch) or `invalid enum value` from state 5.
pub fn decide_conflict<E: SumoEnv + ?Sized>(
    c: &SumoConflict,
    env: &mut E,
    diagnostics: &mut Vec<String>,
) -> Result<ConflictResult, &'static str> {
    let env = RefCell::new(env);
    let diag = RefCell::new(diagnostics);
    // Handlers return the wider `ConflictResult`; keep it so `gap_0x08` survives the
    // narrower `ConflictAreaResult` that `check_conflict_area_gap` passes through.
    let full: Cell<Option<ConflictResult>> = Cell::new(None);
    let err: Cell<Option<&'static str>> = Cell::new(None);
    let keep = |r: ConflictResult| {
        full.set(Some(r));
        to_area(r)
    };
    let conflict_type = match c.kind {
        SumoConflictKind::Crossing { .. } => LaneConflictType::Crossing,
        SumoConflictKind::Merging(_) => LaneConflictType::Merging,
        SumoConflictKind::Branching => LaneConflictType::Default,
    };
    let input = CheckGapInput {
        conflict_type,
        conflict_vehicle_link: c.foe_vehicle_link,
        links: c.links,
        link_keys: c.link_keys,
        own_key: c.own_key,
    };
    let area = check_conflict_area_gap(
        &input,
        || {
            let SumoConflictKind::Crossing {
                state,
                own_vehicle_f64_0x40,
                f64_0x18,
                right_of_way,
                state5_kind,
            } = &c.kind
            else {
                unreachable!()
            };
            let ci = CrossingInput {
                state: *state,
                own_vehicle_f64_0x40: *own_vehicle_f64_0x40,
                f64_0x18: *f64_0x18,
            };
            handle_crossing(
                &ci,
                || {
                    keep(handle_crossing_with_right_of_way(
                        right_of_way,
                        Some(&mut **diag.borrow_mut()),
                    ))
                },
                || {
                    let s5 = State5Input {
                        kind: *state5_kind,
                        own_vehicle_f64_0x40: *own_vehicle_f64_0x40,
                        f64_0x18: *f64_0x18,
                    };
                    match handle_crossing_state5(
                        &s5,
                        || env.borrow_mut().crossing_state5_case0(),
                        || env.borrow_mut().crossing_state5_dc90(),
                    ) {
                        Ok(r) => keep(r),
                        Err(e) => {
                            err.set(Some(e));
                            to_area(ConflictResult {
                                flag: false,
                                gap_0x08: None,
                                gap_0x18: None,
                            })
                        }
                    }
                },
            )
        },
        || {
            let SumoConflictKind::Merging(m) = &c.kind else {
                unreachable!()
            };
            keep(handle_merging(
                m,
                Some(&mut **diag.borrow_mut()),
                || env.borrow_mut().merging_has_right_of_way(),
                || env.borrow_mut().merging_yield(),
            ))
        },
        || keep(handle_branching(Some(&mut **diag.borrow_mut()))),
    )?;
    if let Some(e) = err.get() {
        return Err(e);
    }
    // Crossing states 0/1/2/4 and the same-link shortcut produce only an area result.
    Ok(full.get().unwrap_or_else(|| from_area(area)))
}

type NoStep = fn(f64) -> f64;

/// Lane-change part of [`decide_sumo_step`]: wished direction, then Winner ALC gap acceptance.
/// Reads only `vehicle.pos` and `vehicle.lane_index`.
pub fn decide_sumo_lane_change<E: SumoEnv + ?Sized>(
    vehicle: &SumoVehicle,
    lc: &SumoLaneChange<'_>,
    env: &mut E,
) -> SumoLaneChangeDecision {
    let flags = lane_flags(lc.lanes);
    let wi = wunsch_input(vehicle, lc, &flags);
    let wish = match decide::<NoStep, _>(Request::LaneChange(&wi), env) {
        Decision::LaneChange(o) => o,
        d => unreachable!("{d:?}"),
    };
    let gap_accepted = if wish.dir == 0 {
        None
    } else {
        env.gap_accept_input(wish.dir)
            .map(|g| winner_alc_gap_accept(&g))
    };
    let target_lane = if wish.dir == 0 || gap_accepted == Some(false) {
        None
    } else {
        Some((vehicle.lane_index as i32 + wish.dir as i32) as u8)
    };
    SumoLaneChangeDecision {
        wish,
        gap_accepted,
        target_lane,
    }
}

/// Single adapter API: longitudinal acceleration, lane change, priority/conflict, signal.
pub fn decide_sumo_step<F, E>(input: SumoStepInput<'_, F>, env: &mut E) -> SumoDecision
where
    F: Fn(f64) -> f64,
    E: SumoEnv,
{
    let SumoStepInput {
        vehicle,
        leader,
        driver,
        speed_limit,
        lane_change,
        priority,
        conflict,
        signal,
        sim_time,
    } = input;

    let longitudinal = match decide(
        Request::Longitudinal(step_inputs(&vehicle, &leader, driver, speed_limit)),
        env,
    ) {
        Decision::Longitudinal(o) => o,
        d => unreachable!("{d:?}"),
    };

    let lane_change = lane_change.map(|lc| decide_sumo_lane_change(&vehicle, &lc, env));

    let priority_blocked = priority.map(|p| {
        let mut markers = conflict_markers(p.foes);
        match decide::<NoStep, _>(
            Request::Priority {
                rule: p.rule,
                markers: &mut markers,
            },
            env,
        ) {
            Decision::Priority(b) => b,
            d => unreachable!("{d:?}"),
        }
    });

    let mut conflict_diagnostics = Vec::new();
    let conflict = conflict
        .as_ref()
        .map(|c| decide_conflict(c, env, &mut conflict_diagnostics));

    let signal = signal.map(|ctl| {
        match decide::<NoStep, _>(
            Request::Signal {
                flag: ctl.flag,
                default: &mut ctl.default,
                calling: &mut ctl.calling,
                sim_time,
            },
            env,
        ) {
            Decision::Signal {
                default_next,
                calling_next,
            } => (default_next, calling_next),
            d => unreachable!("{d:?}"),
        }
    });

    SumoDecision {
        longitudinal,
        lane_change,
        priority_blocked,
        conflict,
        conflict_diagnostics,
        signal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conflict_handlers::{ConflictSide, MergingType, classify_merging};
    use crate::lane_change::wunsch_spw_richtung;
    use crate::priority_real::GapEval;
    use crate::signal_real::{SignalGroupSim, Timings, update_signal_groups};
    use crate::step::{StepSource, step};

    #[derive(Default)]
    struct Env {
        fallback_calls: usize,
        gap_calls: usize,
        gap: f64,
        has_row: bool,
        accept: Option<GapAcceptInput>,
    }

    impl Network for Env {
        fn longitudinal_fallback(&mut self) -> f64 {
            self.fallback_calls += 1;
            7.0
        }
        fn evaluate_gap(&mut self, _: &ConflictMarker, _: u64, key: u64) -> GapEval {
            self.gap_calls += 1;
            GapEval {
                gap_a: self.gap,
                gap_b: self.gap,
                item_value: key + 100,
                writes: vec![],
            }
        }
    }

    impl SumoEnv for Env {
        fn merging_has_right_of_way(&mut self) -> bool {
            self.has_row
        }
        fn merging_yield(&mut self) -> bool {
            false
        }
        fn crossing_state5_case0(&mut self) -> ConflictResult {
            ConflictResult {
                flag: true,
                gap_0x08: Some(1.0),
                gap_0x18: None,
            }
        }
        fn crossing_state5_dc90(&mut self) -> bool {
            false
        }
        fn gap_accept_input(&mut self, _: Direction) -> Option<GapAcceptInput> {
            self.accept
        }
    }

    fn vehicle() -> SumoVehicle {
        SumoVehicle {
            pos: 10.0,
            decel: 5.0,
            emergency_decel: 10.0,
            accel: 10.0,
            lane_index: 0,
        }
    }

    fn leader() -> SumoLeader {
        SumoLeader {
            pos: 20.0,
            speed: 0.0,
            vehicle_type: 1,
        }
    }

    // Same driver/state as full_model.rs's longitudinal test.
    fn driver() -> W74Driver<NoStep> {
        W74Driver {
            behavior_flag: false,
            vehicle_params: (0.5, 0.5),
            state: [5.0, 100.0, 4.0, 2.0, 0.0, 1.0, 0.0],
            value_callback: |_| 6.0,
            callback_context: 0.0,
            direction_flag: 0,
            zs: 1.0,
            recovery_flag: true,
        }
    }

    fn input<'a>(speed_limit: f64) -> SumoStepInput<'a, NoStep> {
        SumoStepInput {
            vehicle: vehicle(),
            leader: leader(),
            driver: driver(),
            speed_limit,
            lane_change: None,
            priority: None,
            conflict: None,
            signal: None,
            sim_time: 10.0,
        }
    }

    #[test]
    fn longitudinal_maps_sumo_fields_like_full_model_test() {
        let s = subject_vehicle(&vehicle(), 0);
        assert_eq!((s.route_coord, s.min_acceleration), (10.0, -5.0));
        let direct = step(step_inputs(&vehicle(), &leader(), driver(), 30.0), || 0.0);
        let mut env = Env::default();
        let got = decide_sumo_step(input(30.0), &mut env);
        assert_eq!(got.longitudinal, direct);
        assert_eq!(env.fallback_calls, 0);
        assert_eq!(
            (got.lane_change, got.priority_blocked, got.signal),
            (None, None, None)
        );
        assert!(got.conflict.is_none());

        let got = decide_sumo_step(input(1.0), &mut env);
        assert_eq!(got.longitudinal.source, StepSource::Fallback);
        assert_eq!(got.longitudinal.acceleration, 7.0);
        assert_eq!(env.fallback_calls, 1);
    }

    fn lanes() -> [SumoLane; 3] {
        [SumoLane {
            allowed: true,
            change_left: true,
            change_right: true,
            best_length: 0.0,
            leave_by: 0.0,
        }; 3]
    }

    fn lc(lanes: &[SumoLane], target: Option<u8>) -> SumoLaneChange<'_> {
        SumoLaneChange {
            lanes,
            ongoing_target: target,
            on_route: false,
            dwelling: false,
            tie_dir: 0,
            reserve: 0.0,
            want_left_flag: false,
            want_right_flag: false,
        }
    }

    #[test]
    fn pos_limit_is_lane_change_distance_before_lane_end() {
        assert_eq!(sumo_pos_limit(300.0), 100.0);
        assert_eq!(sumo_pos_limit(150.0), -50.0);
        // Lane 0 ends at 300 m, lane 1 continues: W74 wishes left after 100 m, not 300 m.
        let mut l = lanes();
        for (lane, len) in l.iter_mut().zip([300.0, 2000.0, 2000.0]) {
            lane.best_length = len;
            lane.leave_by = sumo_pos_limit(len);
        }
        let flags = lane_flags(&l);
        let mut c = lc(&l, None);
        c.on_route = true;
        let dir = |pos| {
            let v = SumoVehicle { pos, lane_index: 0, ..vehicle() };
            wunsch_spw_richtung(&wunsch_input(&v, &c, &flags)).dir
        };
        assert_eq!((dir(100.0), dir(100.5)), (0, 1));
    }

    #[test]
    fn lane_indices_convert_sumo_to_vissim() {
        let mut l = lanes();
        l[1].allowed = false;
        l[0].change_left = false;
        let flags = lane_flags(&l);
        assert!(flags[1].blocked && flags[0].no_lane_change_left);
        let wi = wunsch_input(&vehicle(), &lc(&l, Some(2)), &flags);
        assert_eq!((wi.lane, wi.ongoing_lc_target), (1, Some(3)));
    }

    #[test]
    fn lane_change_target_and_gap_acceptance() {
        let l = lanes();
        // Ongoing manoeuvre to SUMO lane 2 from lane 0: wish left (+1), as in full_model.
        let mut env = Env::default();
        let mut i = input(30.0);
        i.lane_change = Some(lc(&l, Some(2)));
        let got = decide_sumo_step(i, &mut env).lane_change.unwrap();
        let flags = lane_flags(&l);
        let expected = wunsch_spw_richtung(&wunsch_input(&vehicle(), &lc(&l, Some(2)), &flags));
        assert_eq!(got.wish, expected);
        assert_eq!(got.wish.dir, 1);
        assert_eq!((got.gap_accepted, got.target_lane), (None, Some(1)));

        // No wish: no target, gap check never asked.
        let mut i = input(30.0);
        i.lane_change = Some(lc(&l, None));
        let got = decide_sumo_step(i, &mut env).lane_change.unwrap();
        assert_eq!((got.wish.dir, got.target_lane), (0, None));
    }

    #[test]
    fn priority_builds_markers_from_foes() {
        let foes = [SumoFoeLink {
            threshold_b: 2.0,
            threshold_a: 2.0,
            link_key: 9,
            approaching: vec![1],
        }];
        let m = conflict_markers(&foes);
        assert_eq!((m[0].context, m[0].items[0].key), (9, 1));
        let rule = PriorityRuleInput {
            use_sc_condition: false,
            sc_condition: 0,
            sc_state: 0,
        };
        let mut env = Env {
            gap: 1.0,
            ..Env::default()
        };
        let mut i = input(30.0);
        i.priority = Some(SumoPriority { rule, foes: &foes });
        assert_eq!(decide_sumo_step(i, &mut env).priority_blocked, Some(true));
        assert_eq!(env.gap_calls, 1);

        // Gap above both thresholds: not blocked.
        env.gap = 3.0;
        let mut i = input(30.0);
        i.priority = Some(SumoPriority { rule, foes: &foes });
        assert_eq!(decide_sumo_step(i, &mut env).priority_blocked, Some(false));
    }

    fn crossing(state: CrossingState, state5_kind: i32) -> SumoConflict {
        SumoConflict {
            kind: SumoConflictKind::Crossing {
                state,
                own_vehicle_f64_0x40: 1.5,
                f64_0x18: 2.0,
                right_of_way: CrossingRowInput {
                    slot_0x08: false,
                    slot_0x10: false,
                    slot_0x18: false,
                    blocking_vehicle: None,
                    slot_0x28: 0.0,
                },
                state5_kind,
            },
            foe_vehicle_link: 5,
            links: [5, 6],
            link_keys: [1, 2],
            own_key: 3,
        }
    }

    #[test]
    fn conflict_routes_crossing_states() {
        let mut env = Env::default();
        let mut d = Vec::new();
        let r = decide_conflict(&crossing(CrossingState::S0, 0), &mut env, &mut d);
        assert_eq!(
            r,
            Ok(ConflictResult {
                flag: true,
                gap_0x08: None,
                gap_0x18: Some(3.5)
            })
        );
        let r = decide_conflict(&crossing(CrossingState::S4, 0), &mut env, &mut d);
        assert_eq!(r.map(|r| r.flag), Ok(false));
        // State 3: right-of-way handler, no blocking vehicle -> proceed, logged.
        let r = decide_conflict(&crossing(CrossingState::S3, 0), &mut env, &mut d);
        assert_eq!(r.map(|r| r.flag), Ok(true));
        assert_eq!(d, vec!["No blocking conflicting vehicle".to_string()]);
        // State 5 kind 0 keeps the env's gap_0x08 through the narrower area result.
        let r = decide_conflict(&crossing(CrossingState::S5, 0), &mut env, &mut d);
        assert_eq!(r, Ok(env.crossing_state5_case0()));
        let r = decide_conflict(&crossing(CrossingState::S5, 11), &mut env, &mut d);
        assert_eq!(r, Err(crate::conflict_handlers::INVALID_ENUM));
    }

    #[test]
    fn conflict_same_link_link_mismatch_merging_and_branching() {
        let mut env = Env::default();
        let mut d = Vec::new();
        let mut c = crossing(CrossingState::S4, 0);
        c.own_key = 2; // other link's key equals own key: shortcut proceed
        assert_eq!(
            decide_conflict(&c, &mut env, &mut d).map(|r| r.flag),
            Ok(true)
        );
        c.foe_vehicle_link = 7;
        assert!(decide_conflict(&c, &mut env, &mut d).is_err());

        let m = MergingInput {
            side: ConflictSide::First,
            row_kind_0x58: 1,
            data_f64_0x28: 0.0,
            data_f64_0x30: 0.0,
            link_f64_0x10: 100.0,
            link_f64_0x40: 5.0,
            own_f64_0x10: 0.0,
            own_f64_0x108: 0.0,
            own_f64_0x4f8: 0.0,
            this_f64_0x10: 0.0,
            this_bool_0x20: false,
        };
        assert_eq!(classify_merging(&m), MergingType::HasRightOfWay);
        let mut c = crossing(CrossingState::S4, 0);
        c.kind = SumoConflictKind::Merging(m);
        env.has_row = true;
        assert_eq!(
            decide_conflict(&c, &mut env, &mut d).map(|r| r.flag),
            Ok(true)
        );
        assert_eq!(d.last().unwrap(), "MergingType::HasRightOfWay");

        c.kind = SumoConflictKind::Branching;
        assert_eq!(
            decide_conflict(&c, &mut env, &mut d).map(|r| r.flag),
            Ok(true)
        );
        assert_eq!(d.last().unwrap(), "Branching never blocks");
    }

    #[test]
    fn signal_matches_update_signal_groups() {
        let t = Timings {
            t38: 5.0,
            t48: 2.0,
            t50: 3.0,
            t58: 4.0,
            t78: 1.0,
        };
        let mut ctl = TwoStageController {
            default: SignalGroupSim::new(2, t),
            calling: SignalGroupSim::new(1, t),
            flag: true,
        };
        let (mut d, mut c) = (ctl.default, ctl.calling);
        update_signal_groups(true, &mut d, &mut c, 10.0);
        let mut i = input(30.0);
        i.signal = Some(&mut ctl);
        let got = decide_sumo_step(i, &mut Env::default());
        assert_eq!(got.signal, Some((d.next, c.next)));
        assert_eq!((ctl.default, ctl.calling), (d, c));
    }
}
