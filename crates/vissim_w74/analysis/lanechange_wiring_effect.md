# Does the W74 lane-change wiring change SUMO behaviour?

Date: 2026-12-02. This follows up `sumo_lanechange_wiring.md` (commit e118c7d5e).

## Setup

- Tree: `worktree-agent-w74` at 744597e5a, unmodified. Debug `sumo.exe` and `netconvert.exe` built into a separate
  target dir (`D:\sumo-rs-target-w74lc`).
- Scenario: `tools/vissim/build_dense_scenario.py --seed 1` (demand scale 1.0, 900 s, step 0.1, built with the Rust
  netconvert). 2400 vehicles are loaded.
- Switch: the existing vType param `vissimW74LaneChange` (read in `MSCFModel_Wiedemann`, used by
  `MSLCM_LC2013::wants_change`). No new env var was needed and no code was changed. The param stays opt-in (default off).
- Runs: wiring on and off, each with `w74ax` at 1.0, 2.0 and 4.0. Every other vType param is as the builder writes it.
  Outputs: lanechange, tripinfo, collision and statistic, with `--collision.action warn`. Seed 1 is the main result.
  Seed 2 was run as a repeat.
- Script: `%TEMP%\opencode\lc_effect\run.py`. It is a scratch file and is not committed.

## Results, seed 1

Lane changes by reason (identical on and off at every `w74ax`):

| w74ax | total | strategic\|urgent | strategic | cooperative\|urgent | keepRight | speedGain | speedGain\|urgent |
|---|---|---|---|---|---|---|---|
| 1.0 | 1042 | 447 | 23 | 92 | 393 | 83 | 4 |
| 2.0 | 989 | 443 | 36 | 99 | 361 | 48 | 2 |
| 4.0 | 322 | 123 | 6 | 25 | 137 | 31 | 0 |

Traffic (identical on and off; "arrived" counts the throughput inside 900 s):

| w74ax | inserted | arrived | mean trip speed (m/s) | mean duration (s) | mean timeLoss (s) | collisions | teleports |
|---|---|---|---|---|---|---|---|
| 1.0 | 1076 | 720 | 8.28 | 233.81 | 104.82 | 0 | 0 |
| 2.0 | 1039 | 666 | 8.20 | 240.26 | 111.20 | 0 | 0 |
| 4.0 | 658 | 187 | 5.73 | 396.39 | 267.94 | 0 | 4 |

For each `w74ax`, the off and on `lc.xml` files are byte-identical after the config header. The `w74ax=2.0` numbers
match the earlier run in `sumo_lanechange_wiring.md` (989 changes, 0 collisions).

Seed 2 shows the same thing. The on and off runs are identical, with lane changes 1075 / 1050 / 251, arrivals
695 / 661 / 143 and mean speeds 8.12 / 8.05 / 4.43 m/s for `w74ax` 1 / 2 / 4. There are 0 collisions, and 4
teleports at `w74ax=4`.

Wall time rises 5-11 % when the wiring is on (for example 88 s -> 95 s at ax=2, seed 1). The hook runs, but its
answer never changes the result. The earlier instrumented run counted 3484 hook answers in 300 s. This run was not
re-instrumented.

## W74 parameter sensitivity

`w74ax` has a large effect: from ax 1 to 4, lane changes fall from 1042 to 322 and arrivals from 720 to 187. That
effect is the same with the wiring on or off, so it comes from W74 car following and insertion (`get_secure_gap`,
following distance), not from W74 lane changing. Through lane changing, `w74ax` currently has zero effect.

## Verdict

**The wiring has no measurable effect on this scenario.** Every metric and the lane-change output are identical,
across 3 `w74ax` values and 2 seeds. Reasons, from reading the hook:

1. W74 only answers inside the stubbed `reserve = speed * 10 s` before the end of the lane. That is LC2013's own
   `LOOK_FORWARD` horizon (×2 for left changes), so LC2013 is already in `strategic|urgent` toward the same best lane.
   Both models read the same `bestLanes`, so the direction always matches. Outside the window W74 returns `None`,
   and LC2013's answer (keepRight, speedGain, cooperative) passes through unchanged.
2. When W74 rejects a follower gap, SUMO's own `blocked` flags (stricter secure gap) already block that change, and
   `MSLaneChanger` ORs them in.
3. The pieces that could make the models differ are still stubs: the real `reserve` (`FUN_180387760`), the real
   `GapParams`, the front and rear-reach checks, and cooperative informing.

To get an effect, port the real `reserve` and the `GapParams` first.
