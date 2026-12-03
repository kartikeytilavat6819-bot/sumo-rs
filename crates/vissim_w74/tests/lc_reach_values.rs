//! Hand-derived values of the W74 front-reach and rear-reach checks (already ported in
//! `lane_change.rs` / `lane_change_gap.rs`). Cooperative informing is NOT covered: no report names
//! it and the only candidate (Simulation.dll 0x1801e4120, 312 lines of link-sequence walking) was
//! not ported (see end of file).

use vissim_w74::lane_change::{RearReachInput, rear_adjacent_reaches_front_earlier as rear};
use vissim_w74::lane_change_gap::{front_closing_rate_ok, front_time_ok};

/// Cruise-only case: vmax <= v, so t_acc = 0 and d = (dist_a - dist_b) / (v - vr) = 20 / 5 = 4.
fn cruise(gross: f64) -> RearReachInput {
    RearReachInput {
        own_speed: 10.0,
        reachable_speed: 10.0,
        front_speed: 15.0,
        rear_speed: 5.0,
        accel: 2.0,
        dist_a: 30.0,
        dist_b: 10.0,
        gross_distance: gross,
    }
}

#[test]
fn rear_reach_boundary_cruise() {
    // gap = gross + 30 - 10; time = gap / (15 - 5); passes when time < 4.
    assert!(rear(&cruise(19.0))); // 39 / 10 = 3.9 < 4
    assert!(!rear(&cruise(20.0))); // 40 / 10 = 4.0, not < 4
    assert!(!rear(&cruise(40.0))); // 6.0
}

#[test]
fn rear_reach_front_not_faster_or_no_distance() {
    assert!(!rear(&RearReachInput { front_speed: 5.0, ..cruise(0.0) })); // |vf| <= |vr|
    assert!(!rear(&RearReachInput { dist_b: 30.0, ..cruise(0.0) })); // dist_a - dist_b = 0
}

#[test]
fn rear_reach_boundary_accelerating() {
    // vmax 20 > v 10: t5 = 5, d4 = 5, s = sqrt(2*2*20 + 25) = sqrt(105), t14 = (s - 5)/2 = 2.6235 < t5,
    // so t_acc = t14, d = 0 and the limit is t14. gap = gross + 20.
    let base = RearReachInput { reachable_speed: 20.0, dist_a: 30.0, dist_b: 10.0, ..cruise(0.0) };
    assert!(rear(&RearReachInput { gross_distance: 6.0, ..base })); // 26 / 10 = 2.6 < 2.6235
    assert!(!rear(&RearReachInput { gross_distance: 7.0, ..base })); // 2.7
}

#[test]
fn rear_reach_nonpositive_gap_always_true() {
    // gap = -30 + 30 - 10 < 0 -> `gap <= 0.0` short-circuits to true
    assert!(rear(&RearReachInput { gross_distance: -30.0, ..cruise(0.0) }));
}

#[test]
fn front_closing_rate_boundaries() {
    // (15 - 5) / (30 - 20) = 1.0 must be < 1 / p418
    assert!(front_closing_rate_ok(15.0, 5.0, 30.0, 20.0, 0.5)); // 1 < 2
    assert!(!front_closing_rate_ok(15.0, 5.0, 30.0, 20.0, 1.0)); // 1 < 1 false
    assert!(!front_closing_rate_ok(15.0, 5.0, 20.0, 20.0, 0.5)); // gap == safe distance
}

#[test]
fn front_time_boundaries() {
    // kind 0: t = (10 - 4) / (-1 - -4) = 2; kind 1: t = -10 / -4 = 2.5; rejects when limit <= t
    assert!(!front_time_ok(0, 2.0, 10.0, 4.0, -1.0, -4.0, 0.0));
    assert!(front_time_ok(0, 2.5, 10.0, 4.0, -1.0, -4.0, 0.0));
    assert!(!front_time_ok(1, 2.5, 10.0, 4.0, -1.0, -4.0, 0.0));
    assert!(front_time_ok(1, 2.6, 10.0, 4.0, -1.0, -4.0, 0.0));
    // floor (+0x698) = 3 lifts t to 3, so limit 2.5 is rejected even for kind 0
    assert!(!front_time_ok(0, 2.5, 10.0, 4.0, -1.0, -4.0, 3.0));
    // equal accelerations: t = f64::MAX, so only an infinite limit passes
    assert!(front_time_ok(0, f64::INFINITY, 10.0, 4.0, -4.0, -4.0, 0.0));
}

// Hook on/off, dense scenario seed 1, w74ax 1.0, 900 s, debug sumo.exe (D:\sumo-rs-target-w74lc, includes
// the 521 reserve/GapParams work), run.py in %TEMP%\opencode\lc_effect:
//   hook off: 281 lane changes (inserted 730, arrived 149)
//   hook on : 372 lane changes (inserted 754, arrived 211)
//   differing: 631 of the 653 <change> lines differ as a symmetric set difference (includes timing/
//   vehicle shifts, not only changed decisions); lc.xml not byte-identical. By count, +91 changes with
//   the hook on (cooperative|urgent 10->17, keepRight 120->143, speedGain 36->53, strategic|urgent 108->155).
// Not done: cooperative informing. No decompile report names it; Simulation.dll 0x1801e4120
// (AdjacentVehiclePrefersOurLane) is the only candidate and was not ported.
