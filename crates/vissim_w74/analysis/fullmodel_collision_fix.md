# FullModel collisions on lane 19_0: trace and fix

Date: 2026-12-02. Follows `project1_calibration3.md` (Result 2).

## Reproduction

Inputs: the Project1 net, `flow` demand, and vType `Wiedemann` with `vissimW74=true` and `vissimW74FullModel=true`
(the W74 params are left at their defaults). Run with `--step-length 0.1 --collision.action warn`, seeds 1–10,
on the shared `debug\sumo.exe`:

| seed | time | follower → leader | lane | gap |
|---:|---:|---|---|---:|
| 1 | 35.20 | `flow_10.3` → `flow_10.1` | `19_0` | −0.54 |
| 4 | 46.00 | `flow_10.4` → `flow_10.3` | `19_0` | −0.46 |

In both cases the follower makes an emergency brake on `:8_0_0` 0.3 s before the collision.

## Trace (temporary debug build, env-gated prints, since reverted)

Seed 1, `follow_speed` call with `pred = flow_10.1` (the leader stands still at pos 6.789 on the 6.85 m lane `19_0`):

| t | lane | v | gap2pred | FullModel speed returned | final v |
|---:|---|---:|---:|---:|---:|
| 34.0 | 8_0 | 12.382 | 9.371 | 12.382 (a = 0) | 12.084 |
| 34.2 | 8_0 | 11.634 | 7.000 | 11.634 (a = 0) | 11.184 |
| 34.4 | 8_0 | 10.734 | 4.808 | 10.734 (a = 0) | 10.284 |
| 34.6 | 8_0 | 9.834 | 2.796 | 9.834 (a = 0) | 9.384 |
| 34.7 | :8_0_0 | 9.384 | 1.858 | 9.384 (a = 0) | 8.934 |
| 34.8 | :8_0_0 | 8.934 | 0.964 | 8.934 (a = 0) | 8.484 |
| 34.9 | :8_0_0 | 8.484 | 0.116 | 7.584 (a = −9, `gap_guard`) | 7.584 |
| 35.0 | :8_0_0 | 7.584 | −0.642 | 7.584 (guard off) | 7.584 |
| 35.1 | 19_0 | 7.584 | −1.401 | 7.584 | 7.162 |
| 35.2 | 19_0 | 7.162 | −2.117 | 7.162 | 6.712 → collision |

Seed 4 (`flow_10.4` following a stopped `flow_10.3`) shows the same pattern. From 45.0 (gap 7.16, v 11.55) the returned
speed is v at every step, the guard first binds at 45.7 (gap 0.222), and the guard is off from 45.8 (gap −0.544).

The only braking comes from `stop_speed` (junction approach at `decel` = 4.5). The collision is reported when
`gap2pred < −(1 − 0.1)·minGap`, because Wiedemann's `collisionMinGapFactor` is 0.1.

## Root cause

The cause is in the SUMO hook (`MSCFModel_Wiedemann::follow_speed`, FullModel branch), not in the network:

1. With the approximate SUMO→VISSIM state mapping, the W74 decision returns acceleration 0 when the car closes in on a
   stopped leader at 12 m/s from 9 m.
2. The only safety check is `gap_guard` (`full_model.rs`). It is a one-step Euler check: it caps the acceleration only when
   the *next* step's gap would go below 0. By then, braking at the emergency decel (9 m/s², enforced by `.max(-emergency_decel)`
   and by `finalizeSpeed`) can no longer stop the car. Also, once `gap2pred <= 0` the guard treats the gap as "not supplied"
   and turns itself off.

So `gap_guard` cannot prevent these collisions in principle, because it ignores stopping distance.

## Fix

`crates/sumo_core/src/microsim/cfmodels/mscf_model_wiedemann.rs`, FullModel branch of `follow_speed`: the returned speed
is capped by SUMO's own stopping-distance-safe speed (the one Krauss uses):

```rust
return min2(
    max2(0., veh.get_speed() + accel * ts()),
    self.maximum_safe_follow_speed(gap2pred, speed, predSpeed, predMaxDecel, false),
);
```

`gap_guard` and its tests are unchanged. The new unit test `vissim_full_model_cap_keeps_gap_to_stopped_leader` replays the
seed-1 state. Without the cap the gap goes negative; with the cap it stays at 0 or above.
`cargo test -p sumo_core --lib mscf_model_wiedemann`: 13 passed.

## Before / after (FullModel default, 10 seeds)

| | before | after |
|---|---:|---:|
| collisions (runs) | 2 (2/10: seeds 1, 4) | **0 (0/10)** |
| emergency brakes | 17 | 4 |
| network mean speed, mph (FCD, all rows) | 20.38 | 20.56 |
| vehicles | 270 | 270 |

Both counts come from the same source build, before and after the one-line change, with the same route file.
The "before" count is identical to the shared `debug\sumo.exe` and to calibration 3.

## Notes

- The "after" binary was built in a throwaway worktree at `16b246645` with only this diff applied. At the time, the shared
  worktree did not compile because another agent's in-progress lane-change edits (`mslcm_lc2013.rs` →
  `vissimLaneChange`) were incomplete.
- Not re-checked: link MAE against VISSIM, the `6_0` and `:5_0_0` collisions from the vType variants in calibration 3,
  and the `vissimFull` (non-FullModel) branch, which keeps its own 2 m predicted-gap check.
- The deeper issue is that W74 returns a = 0 when closing on a stopped car. That comes from the approximate state mapping
  (the `shortcut:` in `vissim_sumo_input`). The cap hides it rather than fixing it.
