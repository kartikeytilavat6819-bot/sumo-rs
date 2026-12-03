//! Hand-derived values of `lane_change::reserve` (FUN_180387760) and `GapParams::VISSIM_DEFAULT`
//! (analysis/lanechange_reserve.md sections 1 and 2).

use vissim_w74::lane_change::{PlatoonFront, ReserveInput, reserve};
use vissim_w74::lane_change_gap::{GapParams, decel_ok, no_rear_assumed_speed};

fn follower() -> ReserveInput {
    ReserveInput {
        platoon_state: 3,
        index: Some(2),
        front: PlatoonFront { b148: false, has_lane: true, b149: false, has_30: true, i38: 1, length: 4.0 },
        entry_gap: 10.0,
        safety_distance: 20.0,
        decel: -2.0,
        speed: 8.0,
    }
}

#[test]
fn platooning_state_outside_2_to_4_gives_zero() {
    for s in [0u8, 1, 5, 255] {
        assert_eq!(reserve(&ReserveInput { platoon_state: s, ..follower() }), 0.0);
    }
}

#[test]
fn first_member_or_unknown_gives_zero() {
    assert_eq!(reserve(&ReserveInput { index: Some(0), ..follower() }), 0.0);
    assert_eq!(reserve(&ReserveInput { index: None, ..follower() }), 0.0);
}

#[test]
fn non_positive_or_nan_excess_gives_zero() {
    // excess = (20 - 4 + 4) - 20 = 0
    assert_eq!(reserve(&ReserveInput { entry_gap: 20.0, ..follower() }), 0.0);
    assert_eq!(reserve(&ReserveInput { entry_gap: 30.0, ..follower() }), 0.0);
    assert_eq!(reserve(&ReserveInput { entry_gap: f64::NAN, ..follower() }), 0.0);
}

#[test]
fn positive_excess_uses_sqrt_deceleration_expression() {
    // excess = 20 - 10 = 10; t = sqrt(2*10 / 2) = sqrt(10); r = -2*0.5*t*t + t*8 = -10.000000000000002 + 8*sqrt(10)
    let t = (20.0f64 / 2.0).sqrt();
    let want = -2.0 * 0.5 * t * t + t * 8.0;
    assert_eq!(reserve(&follower()), want);
    assert!((want - (8.0 * 10f64.sqrt() - 10.0)).abs() < 1e-12); // ~15.298
    // excess 8 (gap 12), v = 6: t = sqrt(8) ; r = -8 + 6 sqrt(8) ~ 8.97
    let r = reserve(&ReserveInput { entry_gap: 12.0, speed: 6.0, ..follower() });
    assert!((r - (6.0 * 8f64.sqrt() - 8.0)).abs() < 1e-12);
    // too slow: -10 + 8*0 -> v = 1: sqrt(10) - 10 < 0 -> clamped to 0
    assert_eq!(reserve(&ReserveInput { speed: 1.0, ..follower() }), 0.0);
}

#[test]
fn gap_params_reject_side() {
    let p = GapParams::VISSIM_DEFAULT;
    // own 10, rear 15: need = 5*1.4 + 10*1.0 = 17; gap 20 -> rem 3; 0 - 25/6 = -4.17 < -3 -> reject
    assert!(!decel_ok(15.0, 10.0, 20.0, false, 0.0, &p));
}

#[test]
fn gap_params_accept_side() {
    let p = GapParams::VISSIM_DEFAULT;
    // gap 30 -> rem 13; 0 - 25/26 = -0.96 >= -3 -> accept
    assert!(decel_ok(15.0, 10.0, 30.0, false, 0.0, &p));
    // no rear vehicle: min(160, 30 + 50) km/h
    assert_eq!(no_rear_assumed_speed(p.p408, p.p400, 50.0), 30.0 / 3.6 + 50.0 / 3.6);
}

// Hook on vs off, dense scenario (tools/vissim/build_dense_scenario.py --seed 1), w74ax 1: see below.
//
// Hook on vs off, 2026-12-02, dense scenario (net in %TEMP%\opencode\lc_effect\net, seed 1, 900 s, step 0.1,
// w74ax 1.0, debug sumo.exe built from this tree, script lc_effect\run.py):
//   lc.xml DIFFERS (off 281 changes, on 372). Off: cooperative|urgent 10, keepRight 120, speedGain 36,
//   strategic 7, strategic|urgent 108. On: 17 / 143 / 53 / 4 / 155. Arrived 149 vs 211, collisions 0 / 0.
//   Caveat: the off run (281 changes, 5 teleports) no longer matches the 1042 changes of
//   lanechange_wiring_effect.md at the same seed and w74ax, so something other than the hook changed
//   between that report and this tree (not investigated).
