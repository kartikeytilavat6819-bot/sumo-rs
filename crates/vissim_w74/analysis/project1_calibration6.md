# Project1 calibration 6: all fixes since calibration 5, re-measured

Date: 2026-12-02. Measurement only: no repo file edited, nothing committed, STATUS.md untouched. Scratch: `%TEMP%\opencode\cal6w\`.

## Bottom line

- **Pooled mean link MAE is 5.49 mph** (Poisson demand, secure-gap, seeds 1-10 x VISSIM seeds 1-3, 30 pairs; sd over pairs 0.89, sd over
  seed means 0.75; sample-weighted pooled 5.24). That is **below the 7.25 target** and below calibration 5's 6.89 (same protocol).
- **Link 18 is below 8 mph in both harnesses (3.20 Poisson, 1.93 replay). Link 17 is below 8 only in the replay (3.51); in the Poisson protocol it is 8.53, so the "17 and 18 below 8" check is only half met there.** It fell from 11.15 (cal 5). The STATUS 12.36 / 12.33 are stale.
- **Collisions: 0** in all 10 Poisson runs and all 3 replay runs (calibration 5: 57 in 10/10 runs; replay on the old net: 17). Emergency brakes 45 in 10 runs (cal 5: 132); replay 15 (old: 31).
- **Matched fraction at 5 s tolerance: 51.3 %** (181 pairs, seeds 1-3), identical to `trajectory_comparison_truescale.md`. The 63.5 % cap does not apply here:
  it was the chance level of the old *regular*-arrival run (63.8 +- 4.0). Under Poisson-vs-Poisson arrivals the chance level is 49.1 +- 5.3, so 51.3 % is at the cap
  and demand-limited, not a model result. It cannot be raised by car-following changes.
- Per-link worse than cal 5: 3 (+0.98, 4 pairs), 15 (+1.91, 15 pairs), 16 (+0.85), 19 (+3.48), 20 (+1.60, 5 pairs). Link 19 is the largest regression (13.89).

## Setup

- Net: `tools/vissim/build_scenario.py` as in the worktree (uncommitted edits included), run with `OUTDIR`/`NET` redirected to `cal6w
et\` so the shared `project1_sumo` was not overwritten.
  Output: 4 inputs, 12 routes, 2 PT vehicles, 1 passive node, 11 curve caps (km/h): 10005 16.98, 10006 14.29, 10011 11.54, 10012 16.67, 10013 51.92, 10016 29.25, 10017 14.64, 10021 11.52, 10022 27.10, 10023 14.62, 10024 26.28.
  Routes now contain connector edges (`c17_7` ...), buses carry `decel=0.85` and timed stops.
- Binaries: `sumo.exe` / `netconvert.exe` copied from the shared target `debug\` (md5 `06d3a244...` / `b2ff4bf9...`, built 20:04 / 13:11).
- Vehicle type: secure-gap (`vissimW74=true`, as emitted by the builder). No FullModel run.
- **Poisson protocol (the cal 5 table):** the builder's `Project1.rou.xml` with flows `end="330"`, `-b 0 -e 330 --step-length 0.1 --collision.action warn`, seeds 1-10,
  link MAE = calibration-4 `profile()`/`pair()` against `nosig_seed{1,2,3}_traj.csv`, window 30.1-330 s, 30 pairs. (`pois6.py`)
- **Replay protocol** (`replay_nosig_per_vehicle.md`, `run6.py` = its `run.py`): every VISSIM vehicle inserted at its own time/lane/speed, seeds 1-3, SUMO seed s vs VISSIM seed s.
  Only change: the route lookup ignores connector edges (`c*`) when matching the observed link path. Insertion within 0.5 s: 96.7 % (405/419; old 95.2 %).
- Matched fraction: `traj2\compare.py` with paths changed and SUMO connector edges counted as internal lanes (they have no numeric id). FCD from the Poisson seeds 1-3.

## Per-link mean speed MAE [mph]

Columns 2-5: Poisson protocol; cal 5 = secure column of `project1_calibration5.md` (10 seeds x 3). Columns 6-8: replay protocol (matched seed, 3 pairs); old = `replay_nosig` `agg.txt` sg on the pre-fix net.

| Link | cal 5 | new | delta | pairs | replay old | replay new | delta |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 2 | 4.78 | 3.05 | -1.73 | 30 | 2.09 | 1.71 | -0.38 |
| 3 | 8.73 | 9.71 | +0.98 | 4 | 3.76 | 4.63 | +0.87 |
| 4 | 7.36 | 7.25 | -0.11 | 30 | 5.27 | 4.75 | -0.52 |
| 5 | 5.64 | 2.97 | -2.67 | 30 | 1.57 | 1.66 | +0.09 |
| 6 | 9.35 | 7.28 | -2.07 | 30 | 7.35 | 5.80 | -1.55 |
| 7 | 5.01 | 3.32 | -1.69 | 30 | 4.22 | 2.78 | -1.44 |
| 8 | 4.45 | 3.48 | -0.97 | 30 | 2.12 | 1.78 | -0.34 |
| 9 | 3.79 | 2.47 | -1.32 | 30 | 1.75 | 1.45 | -0.30 |
| 10 | 4.26 | 2.65 | -1.61 | 30 | 1.12 | 1.02 | -0.10 |
| 11 | 5.90 | 4.56 | -1.34 | 30 | 4.65 | 4.08 | -0.57 |
| 12 | 15.34 | 7.57 | -7.77 | 30 | 11.30 | 6.78 | -4.52 |
| 13 | 4.56 | 2.17 | -2.39 | 30 | 1.71 | 1.39 | -0.32 |
| 14 | 4.08 | 2.74 | -1.34 | 30 | 3.22 | 2.30 | -0.92 |
| 15 | 7.40 | 9.31 | +1.91 | 15 | 3.71 | 6.40 | +2.69 |
| 16 | 8.98 | 9.83 | +0.85 | 30 | 5.89 | 4.55 | -1.34 |
| 17 | 11.15 | 8.53 | -2.62 | 30 | 4.87 | 3.51 | -1.36 |
| 18 | 4.48 | 3.20 | -1.28 | 30 | 2.83 | 1.93 | -0.90 |
| 19 | 10.41 | 13.89 | +3.48 | 28 | 4.47 | 7.64 | +3.17 |
| 20 | 5.49 | 7.09 | +1.60 | 5 | 4.06 | 2.74 | -1.32 |
| 21 | 9.21 | 7.65 | -1.56 | 30 | 7.73 | 7.81 | +0.08 |
| 22 | 8.15 | 4.90 | -3.25 | 30 | 6.66 | 4.72 | -1.94 |
| 23 | 5.24 | 4.70 | -0.54 | 30 | 3.10 | 2.21 | -0.89 |
| **mean** | **6.99** | **5.83** | **-1.16** | | **4.25*** | **3.71*** | **-0.54** |

Mean row: unweighted mean of the 22 link values; the headline numbers (cal 5: 6.89, new: 5.49) are means of per-pair means, which weight links by overlap and differ slightly.
*Replay headline is the mean over 3 matched-seed pairs (4.12/4.66/3.96 old; 3.73/4.20/3.21 new); the table mean is over links.

## Other numbers

| | Poisson, 10 seeds | replay, seeds 1-3 |
|---|---|---|
| mean link MAE (sd pairs / sd seeds) | 5.49 (0.89 / 0.75) | 3.71 matched; 4.55 all 9 pairs |
| seed means | 5.25 5.29 5.47 5.66 5.64 7.37 5.72 5.05 4.74 4.70 | 3.73 4.20 3.21 |
| collisions / emergency brakes | 0 / 45 | 0 (0/0/0) / 15 (8/5/2) |
| link travel time error SUMO - VISSIM, mean / median | | +0.03 / 0.00 s (old -0.11 / -0.20), p90 abs 1.90 (old 2.50) |
| per-vehicle speed RMSE median / p90 | | 5.93 / 11.75 (old 6.61 / 12.08) |

Poisson seed 6 (7.37) is the outlier; without it the mean is 5.28.
Trajectory comparison (Poisson seeds 1-3, 5 s): matched 181 pairs = 51.3 % of VISSIM (2 s: 32.6 %, 10 s: 64.9 %); speed RMSE 9.85 mph (same-exit 7.15; the true-scale report had 8.44 / 6.78),
bias VISSIM - SUMO +2.34 mph (was -0.99), time to end SUMO - VISSIM +6.9 s (was -1.9 s), travel time SUMO 40.4 s vs VISSIM 34.8 s (was 31.2 s).
So per-link speeds improved, but vehicles now spend longer in the network than VISSIM (curve caps and decel lower speeds on links 4, 12, 21: SUMO 20.0/13.6/17.9 mph vs VISSIM 26.8/17.9/23.8 mph in the 3-seed pass).
Note this is a different metric from link MAE; it is not hidden by the 5.49 headline.

## Caveats

- The demand also changed between cal 5 and now (Poisson arrivals, type mix), so the 6.89 -> 5.49 delta is the combined effect asked for, not any one fix. No attribution run was made.
- The STATUS 7.25 +- 1.02 and cal 5's 6.89 are different states of the repo; both are above the new value.
- Links 3, 15, 19, 20 have 4-28 overlapping pairs; their deltas are noisy. 19 (13.89, 28 pairs) is real.
- Matched fraction tolerance 5 s uses connector-as-internal mapping; the old frozen-net value (51.3 %) is reproduced to the pair count.

## Repro

```
export PATH=...; SC=%TEMP%\opencode\cal6w
copy shared target debug\{sumo,netconvert}.exe to %SC%
python %SC%\mk.py              # imports build_scenario with OUTDIR/NET=%SC%
et, --netconvert %SC%
etconvert.exe
copy net\Project1.net.xml frozen
et.xml; net\Project1.rou.xml frozenfter.rou.xml; sumo.exe frozenpython %SC%
un6.py; python %SC%gg6.py        # replay, seeds 1-3 (agg6.txt)
python %SC%\pois6.py; python %SC%	ab.py         # Poisson, seeds 1-10 (pois.json), per-link table
python %SC%\compare6.py 5 sg                      # matched fraction (out_sg_tol5.txt; also 2, 10)
```
