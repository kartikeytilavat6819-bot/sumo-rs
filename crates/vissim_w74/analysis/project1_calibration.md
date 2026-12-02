# Project1 calibration: `vissimW74FullModel` vs `vissimW74` secure-gap

Date: 2026-12-01. Reference: `vissim_ref_60_nosig.csv` (VISSIM, 60 s, signals off, 0.1 s rows).

## Setup

- Network/demand: existing `project1_sumo/Project1.net.xml` + `Project1.rou.xml` from
  `tools/vissim/build_scenario.py` (W74 `ax=2.0`, `bxAdd=2.0`, `bxMult=3.0`).
- **secure-gap**: `vissimW74=true`. **FullModel**: `vissimW74=true` + `vissimW74FullModel=true`
  (`Project1_fullmodel.rou.xml` / `.sumocfg`, a copy with one extra param).
- Binary: the `sumo.exe` built at 12:28 predated `vissimW74FullModel` (commit `de106ef13`, 19:13).
  The flag string wasn't in it, so it would have run FullModel as plain secure-gap. I relinked
  `cargo build -p sumo --bin sumo` (debug, shared target dir) at HEAD `7475c4060`. No code was changed.
- SUMO step 1 s (the default). This port has no `--fcd-output.period`, so VISSIM rows are compared
  only at whole seconds.
- Metric: for each link and each second where both sims have a vehicle on that link,
  error = SUMO link-mean speed − VISSIM link-mean speed (mph). MAE/RMSE are taken over those
  seconds. SUMO internal lanes (`:`) and VISSIM connectors (≥10000) are excluded.
- Outputs: `project1_sumo/fcd_cal_{secure,fullmodel}.xml`, `tripinfo_cal_*.xml`, `run_*.log`;
  script `opencode/cal_scratch/per_link.py`.

## Per-link metrics (mph)

`n` = seconds where both sims have a vehicle on the link. Mean speeds are over all samples on the link.

| Link | n sec | VISSIM mean | secure mean | FullModel mean | secure MAE | FullModel MAE | secure RMSE | FullModel RMSE |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 4  | 7 | 23.15 | 25.47 | 25.47 | 8.40  | 8.40  | 9.61  | 9.61  |
| 5  | 5 | 24.99 | 30.12 | 32.50 | 7.48  | 7.48  | 10.72 | 10.72 |
| 6  | 3 | 33.29 | 31.01 | 31.01 | 4.50  | 4.50  | 5.98  | 5.98  |
| 7  | 3 | 10.73 | 27.25 | 26.90 | 3.09  | 4.16  | 4.07  | 5.12  |
| 8  | 6 / 2 | 32.65 | 9.58 | 27.42 | **31.15** | **7.18** | 31.18 | 8.00 |
| 9  | 0 / 2 | 33.34 | 16.12 | 25.14 | –   | 7.50  | –     | 8.22  |
| 10 | 1 | 33.00 | 22.38 | 25.14 | 13.06 | 11.86 | 13.06 | 11.86 |
| 11 | 1 / 3 | 33.06 | 25.06 | 26.24 | 2.58 | 3.27 | 2.58 | 3.31 |
| 13 | 2 | 32.46 | 34.62 | 34.62 | 0.14  | 0.14  | 0.18  | 0.18  |
| 17 | 6 | 23.30 | 7.53  | 7.17  | 18.97 | 19.24 | 20.77 | 20.99 |
| 23 | 8 | 29.56 | 35.35 | 35.35 | 5.25  | 5.25  | 8.38  | 8.38  |
| 2, 14, 15, 16, 18 | 0 | 31.0 / 29.2 / 29.7 / 21.9 / 31.7 | 36.6 / 25.0 / 5.0 / 7.4 / 30.9 | same as secure | – | – | – | – |
| 3, 12, 21, 22 | 0 | 24.5 / 17.8 / 22.9 / 27.6 | no SUMO vehicle | no SUMO vehicle | – | – | – | – |

### Summary

| | secure-gap | FullModel |
|---|---:|---:|
| Mean per-link MAE, all links with overlap | 9.46 (10 links) | 7.18 (11 links) |
| Mean per-link MAE, the same 10 links | 9.46 | **7.15** |
| Network mean speed (VISSIM 23.93) | 19.28 | 20.79 |
| Vehicles seen (VISSIM 17) | 26 | 26 |
| Completed trips | 21 | 22 |
| Collisions / teleports | 0 | **1** |

The old `fcd_full.xml` (`vissimW74Full`, the hybrid mode) gives 9.89 on the same metric. The
README's 11.37 → 9.30 came from a different metric and older runs, so don't compare it with these numbers.

## Warnings

- **FullModel collision:** `Teleporting vehicle 'flow_10.4'; collision with vehicle 'flow_10.2',
  lane='19_0', gap=-4.73, time=47.00, stage=move.` It then teleports to edge 11. Secure-gap has none.
  This is a safety regression: FullModel's `follow_speed` returns the VISSIM acceleration without
  the SUMO safe-speed cap that `vissimW74Full` keeps.
- Both runs: `SUMO_HOME is not set properly, disabling XML validation` (harmless).
- **Weak evidence:** at most 8 overlapping seconds per link, and about 1 vehicle per link at a time.
  Demand also differs: VISSIM inserts 17 vehicles, SUMO 26. Links 3/12/21/22 never get a SUMO
  vehicle, because the route reconstruction misses them. Most of the remaining error comes from
  demand, routing and insertion, not from car-following.
- Nearly all of the gain is on link 8 (31.15 → 7.18). There, secure-gap vehicles crawl at about
  10 mph behind a queue that VISSIM doesn't have. Links 7, 11 and 17 get slightly worse.

## Recommendation

- Keep **secure-gap (`vissimW74`) as the default** for Project1.
- Keep `vissimW74FullModel` opt-in and experimental. It is more accurate (per-link MAE −24%,
  9.46 → 7.15 mph on the same links) but it causes a real collision.
- Before promoting it, cap its result with SUMO's safe follow speed (as `vissimW74Full` does), or
  reject an acceleration whose predicted gap is negative. Then rerun this comparison and require
  0 collisions.
- Calibrating `ax`/`bx` is not worth it until demand matches (17 vs 26 vehicles) and the missing
  routes on links 3/12/21/22 are fixed. Rerun with 0.1 s steps and several seeds once the port
  supports it.
