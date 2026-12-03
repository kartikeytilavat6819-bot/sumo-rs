# Why the W74 lane-change wiring has no measurable effect

Date: 2026-12-02. Follow-up to `lanechange_wiring_effect.md`, which found the on and off runs byte-identical.

## Verdict: case (c)

The hook runs, and LC2013 uses its answer. But in this scenario the answer always agrees with LC2013's own
answer. That follows from how the hook is built (see the proof below). It is not a bug, so no code was changed.

- (a) "The param never reaches the hook" is false. Every traced request had `ran=true`.
- (b) "LC2013 ignores the answer" is false. `MSLCM_LC2013::wants_change` returns the W74 value whenever it is `Some`,
  and `MSLaneChanger::check_change` uses it as `state = blocked | wants_change(..)` (`ms_lane_changer.rs:2256`).

## Trace

The temporary tracing was an `eprintln!` in `MSLCM_LC2013::wants_change` behind the `W74TRACE` env var, plus a
thread-local flag set inside `vissim_w74_wants_change` once it passes the `vissimLaneChange` check. It has been
removed. Run: dense scenario, seed 1, `w74ax=2.0`, `vissimW74LaneChange=true`, 300 s, debug build.

| | count |
|---|---|
| `wants_change` requests | 719 350 |
| hook reached (`ran=true`) | 719 350 (100 %) |
| W74 returned `None` (no wish, so LC2013's answer passes through) | 715 866 |
| W74 returned `Some` | 3 484 (the same 3 484 as the earlier instrumented run) |
| of those: wants a change / `STAY` (wants the other side) | 2 628 / 856 |
| `Some` answers that match LC2013 on direction, reason and `URGENT` | **3 484 / 3 484** |
| `Some` answers whose bits are a subset of LC2013's bits | 3 484 / 3 484 |
| W74 gap rejections (`BLOCKED_BY_*_FOLLOWER`) | 37. LC2013's answer already had the same blocked bit in all 37 |

Only 67 answers are bit-identical. In the others, W74's answer lacks some bits that LC2013 sets: blocked bits
`0x200`–`0x2000`, and the info bits `AMBLOCKINGFOLLOWER`, `MLEFT`/`MRIGHT` and `AMBACKBLOCKER(_STANDING)`.
Dropping them makes no difference:

- LC2013's blocked bits are MSLaneChanger's own `blocked` argument. The URGENT and STAY branches return
  `getCanceledState(laneOffset)`, which collected `ret | blocked` (`MSLCM_LC2013.cpp:1477`). MSLaneChanger ORs the
  same `blocked` back in (`blocked | ...`, then `checkChangeBeforeCommitting`).
- `AMBLOCKINGFOLLOWER` and `AMBACKBLOCKER*` are read only in code that is commented out in C++ `_patchSpeed`.
  `MLEFT`/`MRIGHT` are read only at `MSLCM_LC2013.cpp:1670`, after the URGENT/STAY returns. Those returns are always
  taken while W74 answers.
- `AMBLOCKINGLEADER` (0x10000) and `AMBLOCKINGFOLLOWER_DONTBRAKE` (0x200000), the two bits `_patchSpeed` does read,
  were never dropped.

## The code path that makes them agree

The hook (`MSCFModel_Wiedemann::vissim_lane_change_state` → `decide_sumo_lane_change` → `wunsch_spw_richtung`)
wants a change only when `cur.pos_limit - reserve < pos` and a neighbour lane has a larger `best_length`. Both
values come from `LaneQ::length`, and `reserve = speed * 10` is a shortcut. That condition is:

    L - pos < v * 10                       (L = LaneQ::length of the current lane, v = speed)

LC2013 goes `STRATEGIC|URGENT` toward `bestLaneOffset` when `currentDistDisallows(usableDist, bestLaneOffset, laDist)`
holds (`MSLCM_LC2013.cpp:1353`):

    usableDist / |bestLaneOffset| < laDist
    usableDist = max(L - pos - occupation, driveToNextStop)        (<= L - pos without a stop ahead)
    laDist     = myLookAheadSpeed * 10 * (1 right | lookaheadLeft=2 left) + 2 * lengthWithGap

`myLookAheadSpeed` is never below the current speed: it jumps to `v` immediately and only decays slowly
(`MSLCM_LC2013.cpp:1257`). So `laDist >= v*10 + 2*lengthWithGap > v*10 = reserve`, and `|bestLaneOffset| >= 1`.
Whenever the W74 condition holds, the LC2013 condition already holds:

    usableDist/|off| <= L - pos < v*10 < laDist

Both read the same `bestLanes`, so the direction matches too. W74 steps toward the adjacent lane with the larger
`LaneQ::length`, and LC2013 steps toward the lane with the largest one. The W74 window is therefore a strict
subset of LC2013's urgent-strategic window. Inside it the two answers match on direction and reason. Outside it
W74 says `None`. A stopped vehicle has `reserve = 0`, so W74 never fires for it.

## Re-run (same two configs, `w74ax=2.0`, seed 1, 900 s)

| wiring | lane changes | strategic\|urgent | keepRight | inserted | arrived | mean speed | timeLoss | collisions |
|---|---|---|---|---|---|---|---|---|
| off | 989 | 443 | 361 | 1039 | 666 | 8.20 | 111.20 | 0 |
| on | 989 | 443 | 361 | 1039 | 666 | 8.20 | 111.20 | 0 |

`lc.xml` is byte-identical after the header, the same as in `lanechange_wiring_effect.md`. **The metric correctly
does not change.** With the current shortcuts, W74 lane changing cannot change SUMO's behaviour.

## What would make it matter

The `reserve = speed * 10` shortcut puts the W74 window inside LC2013's. Two things would let W74 diverge:

1. Decode the real W74 reserve (`FUN_180387760`). If it is longer than LC2013's `laDist`, W74 would act earlier.
2. Port the real `GapParams` and the front/rear-reach checks. Today W74 rejects a follower gap only where SUMO's
   own `blocked` flags already block it.

The dropped `MLEFT`/`MRIGHT` bits are not a latent issue today. `MSLCM_LC2013::prepareStep` runs at the end of
every action step's `executeMove` (`ms_vehicle.rs:3768`). Unless the vehicle is in a continuous lane change, it
cuts `myOwnState` down to `LCA_WANTS_LANECHANGE` (or 0). So the bits are gone before the next `_wantsChange`
reads them at `MSLCM_LC2013.cpp:1670`, with or without W74. They matter only with `--lanechange.duration > 0`
(`isChangingLanes()`). In that case merge them back in (`w74 | (result & 0xffff0000)`).

## Independent cross-check of the effective decision

A second trace run (same config, 300 s) also logged MSLaneChanger's `blocked` argument. It compared what
`check_change` actually acts on, `blocked | answer`, for the W74 and LC2013 answers. "Decision" here means the
`LCA_WANTS_LANECHANGE` bits, `(state & LCA_BLOCKED) != 0`, and the reason/urgency bits (`& 0x1ff`):

| | count |
|---|---|
| `Some` answers with the same decision | 3 484 / 3 484 |
| bit-identical after `blocked \|` | 2 628. The other 856 differ only in `0x60000`/`0x80000`/`0x4000000`/`0x8000000` info bits |
| LC2013 blocked bits not already in `blocked` | 0 / 3 484 |
| W74 wants a change and `blocked` has no block bit for that side | 15. LC2013 also changes in all 15 |

The re-run at ax=2.0 on the current HEAD (1dec4e18b) also gave identical `lc.xml` and `tripinfo` for on and off.
