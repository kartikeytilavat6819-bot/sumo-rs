# Lane-change counts: VISSIM oracle vs SUMO (hook off/on, w74ax 1/4)

Date: 2026-12-02. Measurement only; script `tools/vissim/lc_count_vs_vissim.py` (not committed).

## Result: the comparison is degenerate, every count is 0

Project1 is a **single-lane network**. In all six oracle trajectories (`nosig_seed{1,2,3}_traj.csv`, `sigon_seed{1,2,3}_traj.csv`)
the `lane` column is `<link>-1` on every one of 46758 / 46160 / 44629 (nosig) samples, and the same holds for sigon. The true-scale SUMO net
(`p1demand/frozen/net.xml`) is also one lane per edge. A vehicle's lane index can never change within a link, so no lane change exists to count.

## Setup actually run

- VISSIM: per stable vehicle (veh_no per seed), lane index change within one link, split left (index up) / right (index down), type 300 skipped.
- SUMO: the `replay_nosig_per_vehicle.md` harness (VISSIM departures replayed, secure-gap vTypes, `-e 330`, step 0.1, `--seed s` for VISSIM seed s),
  `sumo.exe` copied from the shared target (`debug\sumo.exe`, 2026-12-02 19:57, after the reserve/GapParams port). Variants: `vissimW74LaneChange`
  off/on x `w74ax` 1.0/4.0, seeds 1-3 (12 runs). Lane changes counted from the FCD lane index (`<edge>_<idx>`), internal lanes excluded.

## Table (mean over seeds 1-3; every cell identical)

| | VISSIM | off ax1 | off ax4 | on ax1 | on ax4 |
|---|---:|---:|---:|---:|---:|
| total lane changes (per seed 1/2/3) | 0/0/0 | 0/0/0 | 0/0/0 | 0/0/0 | 0/0/0 |
| left / right | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| per link (all 22 links + connectors) | 0 | 0 | 0 | 0 | 0 |
| mean absolute per-link count error | – | 0 | 0 | 0 | 0 |
| total error vs VISSIM | – | 0 | 0 | 0 | 0 |

Best variant: all four tie at error 0. **The hook does not move the total toward VISSIM, because there is nothing to move: both sides are 0.**
This is a property of the scenario, not evidence that the hook is right. It validates nothing about lane changing.

## What would test it

A multi-lane VISSIM oracle (the dense scenario `build_dense_scenario.py` has more lanes, but no VISSIM reference run exists for it). With one,
the script works unchanged apart from the CSV path: it already counts per link and direction. STATUS.md section 2 (lane change never compared
with a VISSIM trace) stays open.
