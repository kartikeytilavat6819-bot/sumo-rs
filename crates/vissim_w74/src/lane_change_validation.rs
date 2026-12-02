//! Validation harness for the W74 lane-change model (`lane_change`, `lane_change_gap`).
//!
//! Four properties, each a pure check over the ported functions:
//! - gap safety: `winner_alc_gap_accept` never accepts a closing rear gap at or below the
//!   safety threshold that `decel_ok` uses (`max(+0x320, dv * factor + v * +0x3f8)`);
//! - mandatory change: `wunsch_spw_richtung` asks for the change, and it is executed, before
//!   the turn-off position;
//! - determinism: the same seed gives a bit-identical decision trace;
//! - cooperative braking: the rear vehicle of the target lane has to brake only once its new
//!   leader (the changer) slows below it.
//!
//! Not checked: a rear vehicle slower than the changer (`dv <= 0`) is never rejected by the
//! deceleration check, whatever the gap; VISSIM leaves that case to the opaque
//! `DoesFrontVehicleAllowLaneChange` / `FUN_1801ab1c0` inputs.

use crate::desired_distance::desired_distance;
use crate::lane_change::{
    Direction, LaneFlags, LaneInfo, LinkLanes, RearReachInput, WunschInput, wunsch_spw_richtung,
};
use crate::lane_change_gap::{
    AdjRear, Bound, GapAcceptInput, GapParams, decel_ok, winner_alc_gap_accept,
};
use crate::rng::Xoshiro256pp;
use crate::z_sample::sample_z;

/// W74 default `ax` (`FollowingBehavior::ax`, `w74ax`).
pub const W74_AX: f64 = 2.0;
/// W74 default `bx_add` / `bx_mult` (controller and mapping defaults).
pub const W74_BX_ADD: f64 = 2.0;
pub const W74_BX_MULT: f64 = 3.0;

/// Gap a closing rear vehicle must leave, as computed inside `decel_ok`; `None` when the rear
/// vehicle is not faster than the changer (no threshold applies).
pub fn safety_threshold(
    p: &GapParams,
    rear_speed: f64,
    own_speed: f64,
    changing: bool,
) -> Option<f64> {
    let own_abs = own_speed.abs();
    let dv = rear_speed - own_abs;
    if dv <= 0.0 {
        return None;
    }
    let factor = if changing { p.p430 } else { p.p3f0 };
    let need = dv * factor + own_abs * p.p3f8;
    Some(if p.p320 <= need { need } else { p.p320 })
}

/// False when the input accepts a lane change into a rear gap at or below the threshold.
pub fn gap_safety_holds(i: &GapAcceptInput) -> bool {
    let Some(r) = &i.rear else { return true };
    if !i.lateral {
        return true;
    }
    match safety_threshold(&i.params, r.speed.abs(), i.own_speed, i.changing) {
        Some(t) if r.gap <= t => !winner_alc_gap_accept(i),
        _ => true,
    }
}

/// A vehicle driving towards a turn-off that requires leaving its current lane.
pub struct MandatoryScenario<'a> {
    pub lanes: &'a [LaneFlags],
    pub lane: u8,
    pub cur: LaneInfo,
    pub left: LaneInfo,
    pub right: LaneInfo,
    pub reserve: f64,
    pub start: f64,
    pub turn_off: f64,
    /// Distance travelled per step (speed * step length).
    pub step: f64,
}

impl MandatoryScenario<'_> {
    fn wunsch(&self, pos: f64) -> Direction {
        wunsch_spw_richtung(&WunschInput {
            lane: self.lane,
            lanes: LinkLanes(self.lanes),
            ongoing_lc_target: None,
            pos,
            on_route: true,
            dwelling: false,
            cur: self.cur,
            left: self.left,
            right: self.right,
            reserve: self.reserve,
            want_left_flag: true,
            want_right_flag: true,
        })
        .dir
    }

    /// First position before the turn-off where a change is wished and `gap_ok(pos)` lets it
    /// happen, with its direction; `None` means the turn-off was missed.
    pub fn run(&self, mut gap_ok: impl FnMut(f64) -> bool) -> Option<(f64, Direction)> {
        let mut k = 0u32;
        loop {
            let pos = self.start + k as f64 * self.step;
            if self.turn_off <= pos {
                return None;
            }
            let dir = self.wunsch(pos);
            if dir != 0 && gap_ok(pos) {
                return Some((pos, dir));
            }
            k += 1;
        }
    }
}

/// Gap parameters with the minimum distance `+0x320` taken from the W74 desired distance.
/// shortcut: +0x320 = W74 desired distance and the other factors copy the lane_change_gap test
/// fixture; replace with decoded behaviour values once +0x3f0..+0x430 are mapped.
pub fn w74_gap_params(z: f64, own_speed: f64) -> GapParams {
    GapParams {
        p0c0: 100.0,
        p400: 36.0,
        p408: 100.0,
        p3f0: 1.0,
        p430: 2.0,
        p3f8: 0.5,
        p320: desired_distance(W74_AX, W74_BX_ADD, W74_BX_MULT, z, own_speed),
        p3e8: -3.0,
        p410: -2.0,
    }
}

/// Lateral gap check against a real rear vehicle only (no adjacent front vehicle).
pub fn rear_gap_input(p: GapParams, own_speed: f64, rear_speed: f64, gap: f64) -> GapAcceptInput {
    GapAcceptInput {
        lc_model: 4,
        changing: false,
        lateral: true,
        front_allows: true,
        ab1c0_ok: true,
        has_param3: false,
        param3_bound: Bound::NegMax,
        adj_front: None,
        rear: Some(AdjRear {
            is_real: true,
            speed: rear_speed,
            gap,
            reach: RearReachInput {
                own_speed,
                reachable_speed: own_speed,
                front_speed: 0.0,
                rear_speed,
                accel: 1.0,
                dist_a: 0.0,
                dist_b: 0.0,
                gross_distance: 0.0,
            },
        }),
        own_speed,
        own_e0: 0.0,
        own_698: 0.0,
        link_220: 0.0,
        params: p,
    }
}

/// Seeded random gap decisions plus one mandatory change, as raw bits; asserts gap safety on
/// every draw.
pub fn seeded_trace(seed: u64, vehicles: usize) -> Vec<u64> {
    let mut rng = Xoshiro256pp::from_seed(seed);
    let mut trace = Vec::new();
    let lanes = [LaneFlags::default(); 2];
    for _ in 0..vehicles {
        let z = sample_z(&mut rng);
        let own = 10.0 + 10.0 * rng.next_f64();
        let rear = own + (10.0 * rng.next_f64() - 3.0);
        let gap = 5.0 + 60.0 * rng.next_f64();
        let i = rear_gap_input(w74_gap_params(z, own), own, rear, gap);
        assert!(gap_safety_holds(&i), "unsafe gap accepted: {gap} at z {z}");
        let s = MandatoryScenario {
            lanes: &lanes,
            lane: 1,
            cur: LaneInfo { value: 100.0, pos_limit: 200.0, tie_dir: 0 },
            left: LaneInfo { value: 500.0, pos_limit: 0.0, tie_dir: 0 },
            right: LaneInfo::default(),
            reserve: 100.0 * z,
            start: 0.0,
            turn_off: 300.0,
            step: own * 0.1,
        };
        let changed = s.run(|_| winner_alc_gap_accept(&i)).map_or(u64::MAX, |(p, _)| p.to_bits());
        trace.extend([z.to_bits(), gap.to_bits(), winner_alc_gap_accept(&i) as u64, changed]);
    }
    trace
}

/// Does the rear vehicle have to brake for its leader? Probes `decel_ok` with zero
/// deceleration tolerance (`+0x3e8 = 0`, own `+0xe0 = 0`): it rejects iff braking is needed.
pub fn rear_must_brake(p: &GapParams, rear_speed: f64, leader_speed: f64, gap: f64) -> bool {
    !decel_ok(rear_speed, leader_speed.abs(), gap, false, 0.0, &GapParams { p3e8: 0.0, ..*p })
}

/// Leader accelerates at `leader_accel` from `v0` (floored at 0), rear keeps `v0`; returns the
/// first step at which the rear vehicle must brake.
pub fn first_cooperative_brake(
    p: &GapParams,
    v0: f64,
    leader_accel: f64,
    gap0: f64,
    dt: f64,
    steps: u32,
) -> Option<u32> {
    let (mut v_lead, mut gap) = (v0, gap0);
    for k in 0..steps {
        if rear_must_brake(p, v0, v_lead, gap) {
            return Some(k);
        }
        let v_next = (v_lead + leader_accel * dt).max(0.0);
        gap += (v_lead + v_next) * 0.5 * dt - v0 * dt;
        v_lead = v_next;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::z_sample::Z_MEAN;

    #[test]
    fn w74_threshold_values() {
        // desired distance at v=16, z=0.5: 2 + 3.5 * 4 = 16
        let p = w74_gap_params(Z_MEAN, 16.0);
        assert_eq!(p.p320, 16.0);
        // rear 20 vs own 16: need 4 * 1 + 16 * 0.5 = 12 < 16
        assert_eq!(safety_threshold(&p, 20.0, 16.0, false), Some(16.0));
        // changing uses +0x430 = 2: 4 * 2 + 8 = 16, still 16
        assert_eq!(safety_threshold(&p, 20.0, 16.0, true), Some(16.0));
        // rear 30: 14 + 8 = 22 > 16
        assert_eq!(safety_threshold(&p, 30.0, 16.0, false), Some(22.0));
        assert_eq!(safety_threshold(&p, 16.0, 16.0, false), None);
    }

    #[test]
    fn never_accepts_gap_below_threshold() {
        let p = w74_gap_params(Z_MEAN, 16.0);
        for g in 0..=40 {
            let i = rear_gap_input(p, 16.0, 20.0, g as f64);
            assert!(gap_safety_holds(&i), "gap {g}");
        }
        assert!(!winner_alc_gap_accept(&rear_gap_input(p, 16.0, 20.0, 16.0)));
        // rem 4: 0 - 16 / 8 = -2 >= -3 -> accepted just above the threshold
        assert!(winner_alc_gap_accept(&rear_gap_input(p, 16.0, 20.0, 20.0)));
        // rem 1: -8 < -3 rejected by the deceleration limit, not the threshold
        assert!(!winner_alc_gap_accept(&rear_gap_input(p, 16.0, 20.0, 17.0)));
    }

    #[test]
    fn non_lateral_check_is_out_of_scope() {
        // Without the lateral flag VISSIM skips the rear-gap check; the harness claims nothing.
        let p = w74_gap_params(Z_MEAN, 16.0);
        let mut i = rear_gap_input(p, 16.0, 20.0, 10.0);
        i.lateral = false; // the deceleration check is skipped entirely
        assert!(winner_alc_gap_accept(&i));
        assert!(gap_safety_holds(&i)); // only lateral checks are claimed
    }

    fn scenario(lanes: &[LaneFlags]) -> MandatoryScenario<'_> {
        MandatoryScenario {
            lanes,
            lane: 1,
            cur: LaneInfo { value: 100.0, pos_limit: 200.0, tie_dir: 0 },
            left: LaneInfo { value: 500.0, pos_limit: 0.0, tie_dir: 0 },
            right: LaneInfo::default(),
            reserve: 50.0,
            start: 0.0,
            turn_off: 300.0,
            step: 1.25,
        }
    }

    #[test]
    fn mandatory_change_before_turn_off() {
        let lanes = [LaneFlags::default(); 3];
        let s = scenario(&lanes);
        // wish starts once 200 - 50 < pos: 150 is not, 151.25 is
        assert_eq!(s.run(|_| true), Some((151.25, 1)));
        // target-lane gap closed until 250: change still happens there
        assert_eq!(s.run(|p| 250.0 <= p), Some((250.0, 1)));
        // gap never opens before the turn-off: harness reports the miss
        assert_eq!(s.run(|p| 300.0 <= p), None);
    }

    #[test]
    fn mandatory_change_blocked_by_restriction() {
        let mut lanes = [LaneFlags::default(); 3];
        lanes[0].no_lane_change_left = true;
        assert_eq!(scenario(&lanes).run(|_| true), None);
    }

    #[test]
    fn deterministic_for_same_seed() {
        let a = seeded_trace(42, 50);
        assert_eq!(a, seeded_trace(42, 50));
        assert_ne!(a, seeded_trace(43, 50));
        for seed in 0..20 {
            seeded_trace(seed, 50); // asserts gap safety on every draw
        }
    }

    #[test]
    fn cooperative_braking_only_when_leader_decelerates() {
        let p = w74_gap_params(Z_MEAN, 16.0);
        assert_eq!(first_cooperative_brake(&p, 16.0, 0.0, 50.0, 0.1, 200), None);
        assert_eq!(first_cooperative_brake(&p, 16.0, 1.0, 50.0, 0.1, 200), None);
        // leader at 15.8 after one step: dv 0.2 > 0 -> rear must brake
        assert_eq!(first_cooperative_brake(&p, 16.0, -2.0, 50.0, 0.1, 200), Some(1));
        assert!(!rear_must_brake(&p, 16.0, 16.0, 50.0));
        assert!(rear_must_brake(&p, 16.0, 15.9, 50.0));
    }
}
