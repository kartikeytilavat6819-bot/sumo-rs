# Project1 calibration 3: re-run after the W74 dispatch and FullModel collision fixes

Date: 2026-12-01. Reference: `vissim_ref_60_nosig.csv` (VISSIM, 60 s, signals off, 0.1 s rows, 17 vehicles).
Follows `project1_calibration2.md` and uses the same metric, network, routes and `flow` demand.
No Rust code was changed.

## Setup

- Binary: rebuilt `sumo.exe` (`cargo build -p sumo`, 22:45) at `f512d6a56`, which includes
  `0ad4fdcce Fix W74 parameter dispatch and FullModel collision guard`. The binary was copied to
  `opencode/cal3/sumo.exe` so that other agents' builds could not change it during the sweep.
- Script: `opencode/cal3/cal3.py` is `cal2.py` with one change: if the FCD file is empty it retries once
  (this happened once and did not happen on the rerun). The aggregation script is `opencode/cal3/agg.py`. Raw results:
  `opencode/cal3/{w74grid,extreme,vtgrid}.json`, and the summaries are in `*.txt`.
- Metric: for each link and each 0.1 s step where both sims have a vehicle on it, error = |SUMO − VISSIM
  link-mean speed| (mph). Per-link MAE, then the mean over the links that overlap. "pooled" weights each link by its overlap steps.
  Collisions are counted with `--collision.action warn`.
- Demand: `flow` only. Calibration 2 showed that `matched` was worse for every config.
- Reproducibility check (23:2x): the shared `debug\sumo.exe` is byte-identical to `cal3/sumo.exe`. The only later change
  to the W74 code (`ade08b665`) is test formatting in `full_model.rs`. All four key configs below were re-run for seeds 1–10,
  and every number reproduced exactly (MAE, sd, pooled, network mean, collisions, emergency brakes).

## Sweeps

| Sweep | Configs | Seeds | Runs |
|---|---|---:|---:|
| `w74ax` {1.5,2,2.5} × `w74bxAdd` {1.5,2,2.5,3} × `w74bxMult` {2,3,4}, both models | 72 | 10 | 720 |
| Extreme W74 (`ax` 0.5/10, `bxAdd` 0.5/10, `bxMult` 0.5/15), both models | 16 | 3 | 48 |
| vType `security` {def,0,1} × `estimation` {def,0,1} × `accel` {def,1.5,3.5} × `speedFactor` {def,0.9,1.0}, both models | 162 | 10 | 1620 |

## Result 1: the W74 params are still inert, in both models

Across all 36 W74 combinations × 10 seeds, the results are **bit-identical** in each model
(secure 9.50 ± 1.17 / net 22.16; FullModel 8.90 ± 0.98 / net 22.04). The extreme values change nothing either.
The fix commit only added unit tests to `mscf_model_wiedemann.rs`. Those tests show that the params do reach
`get_secure_gap` through the vtable (53 → 56/57/63 m). The cause of the inertness is in the simulation:

- In SUMO, `get_secure_gap` is only used by lane-changing and insertion (`ms_lane.rs`, `ms_lane_changer.rs`, `lcmodels/*`),
  never by `follow_speed`. Project1 is mostly single-lane and sparse (about 25 vehicles per 60 s), so that gap never binds.
- FullModel feeds `vissim_secure_gap` into `state[2]` (`mscf_model_wiedemann.rs:434-441`). Since the output doesn't change,
  the slot-13 longitudinal codes do not read `state[2]` on this network either.

**Calibrating `w74ax`/`w74bxAdd`/`w74bxMult` against Project1 is still meaningless.** A multi-lane or dense scenario is needed
before they can have an effect.

## Result 2: FullModel still collides

| | calibration 2 | calibration 3 |
|---|---|---|
| FullModel default, collisions (runs) | 2 (2/10) | 2 (2/10) |
| FullModel default, emergency brakes | 14 | 17 |
| FullModel default, mean link MAE / network mean | 8.90 / 22.23 | 8.90 / 22.04 |
| FullModel vType variants with 0 collisions over 10 seeds | – | **0 of 81** |
| FullModel vType runs with ≥1 collision | – | 226 / 810 (464 collisions) |
| secure-gap collisions | 0 | 0 (all 1170 runs) |

- The same two collisions as before are still there on lane `19_0`: `flow_10.3`→`flow_10.1` with gap −0.54 at t=35.2 (seed 1),
  and `flow_10.4`→`flow_10.3` with gap −0.46 at t=46.0 (seed 4). **The `gap_guard` in `full_model.rs` does not prevent them.**
  The likely explanations: the leader is on a different lane or an internal lane when `follow_speed` is called with
  `pred = null` (where the FullModel path is skipped), the binding speed comes from another path (`stop_speed` or junction
  approach), or `gap2pred` (after minGap) is not the gap that collides. This needs a code-level trace.
- Collisions by lane over all FullModel runs: `6_0` 209, `19_0` 201, `17_0` 48, `:5_0_0` 41, `4_0` 28, `:1_7_0` 6, `16_0` 3.
  `security=1` alone makes it worse: 11 collisions in 3 of 10 seeds, and 35 emergency brakes.

## Result 3: vType tuning (`flow`, 10 seeds, mean ± sd over seeds; VISSIM network mean 23.93 mph)

| Model / vType | mean link MAE | pooled MAE | network mean | collisions (runs) | emergency brakes |
|---|---:|---:|---:|---:|---:|
| secure, default | 9.50 ± 1.17 | 9.90 | 22.16 | 0 (0/10) | 4 |
| **secure, `security=0 accel=3.5`** | **8.91 ± 1.03** | 9.66 | 24.10 | **0 (0/10)** | **0** |
| secure, `security=1 accel=3.5` (best in calibration 2) | 9.06 ± 1.00 | 10.10 | 22.53 | 0 (0/10) | 4 |
| secure, `accel=3.5` | 9.24 ± 1.09 | 10.03 | 23.19 | 0 (0/10) | 4 |
| secure, `speedFactor=0.9` | 10.66 ± 2.08 | 11.12 | 19.59 | 0 (0/10) | 4 |
| FullModel, default | 8.90 ± 0.98 | 9.37 | 22.04 | 2 (2/10) | 17 |
| FullModel, `security=1 accel=3.5` | 8.56 ± 0.99 | 9.31 | 22.93 | 1 (1/10) | 12 |
| FullModel, `security=0 accel=3.5` | 8.57 ± 1.00 | 9.30 | 24.17 | 1 (1/10) | 3 |
| FullModel, `security=1` | 9.11 ± 1.10 | 9.57 | 21.69 | 11 (3/10) | 35 |

- `speedFactor=1.0` gives the same result as the default, and `estimation` has no effect at `accel=3.5`. Both are left out above.
- The secure-gap and calibration-2 rows match calibration 2 exactly. The fix did not change secure-gap behaviour.
- FullModel vs secure at the best vType: −0.34 mph mean link MAE, against seed sd ≈ 1.0. That difference is noise, and FullModel pays for it with collisions.

## Per-link MAE (mph; mean over the seeds that overlap, overlap seed count in brackets)

| Link | VISSIM mean | secure default | secure `security=0 accel=3.5` | FM default | FM `security=0 accel=3.5` |
|---:|---:|---:|---:|---:|---:|
| 4  | 23.21 | 10.04 (10) | 10.45 (10) | 10.02 (10) | 10.44 (10) |
| 5  | 24.92 | 6.87 (10)  | 6.88 (10)  | 6.97 (10)  | 6.88 (10)  |
| 6  | 33.15 | 12.10 (10) | 10.43 (10) | 8.97 (10)  | 8.98 (10)  |
| 7  | 10.68 | 19.64 (10) | 21.40 (10) | 19.62 (10) | 21.26 (10) |
| 8  | 32.62 | 7.09 (10)  | 6.44 (10)  | 4.88 (10)  | 4.89 (10)  |
| 9  | 33.28 | 7.22 (10)  | 5.84 (10)  | 5.77 (10)  | 5.39 (10)  |
| 10 | 33.12 | 9.48 (10)  | 8.64 (10)  | 8.59 (10)  | 8.59 (10)  |
| 11 | 33.05 | 5.63 (7)   | 3.65 (7)   | 5.63 (7)   | 3.33 (8)   |
| 13 | 32.46 | 4.99 (10)  | 5.77 (10)  | 5.42 (10)  | 5.70 (10)  |
| 14 | 29.02 | 4.10 (9)   | 3.33 (9)   | 4.45 (9)   | 3.34 (9)   |
| 15 | 29.57 | 32.09 (2)  | 30.71 (1)  | 32.09 (2)  | 30.71 (1)  |
| 16 | 24.69 | 21.63 (6)  | 21.96 (6)  | 21.84 (6)  | 21.96 (6)  |
| 17 | 22.53 | 10.29 (10) | 9.71 (10)  | 10.74 (10) | 9.71 (10)  |
| 18 | 31.26 | 4.89 (6)   | 2.99 (6)   | 2.81 (6)   | 2.93 (6)   |
| 23 | 29.62 | 5.99 (10)  | 6.25 (10)  | 6.31 (10)  | 6.42 (10)  |

Links 2, 3, 12, 21 and 22 still have no overlap. The dominant errors are the same as in calibration 2 and do not come from car-following:
link 7 yielding (VISSIM 10.7 mph), queueing on links 15/16, and missing routes on 12/21/22.

## Best configuration

**secure-gap (`vissimW74=true`, no FullModel), `flow` demand, vType `security="0" accel="3.5"`, step 0.1 s.**
It scores 8.91 ± 1.03 mean link MAE (−6.2% against the default 9.50) and has 0 collisions and 0 emergency brakes in 10/10 seeds.
This replaces the calibration-2 pick `security=1 accel=3.5` (9.06, 4 emergency brakes). The gain is still within the seed sd.

Do not use FullModel for Project1 yet: none of its 81 vType variants is collision-free.

## Next steps

1. Trace the `19_0`/`6_0` FullModel collisions. Find which speed path (pred null, `stop_speed`, junction) lets the vehicle bypass `gap_guard`.
2. Validate the W74 gap params on a multi-lane or dense scenario where `get_secure_gap` binds.
3. Fix link 7 yielding, the link 15/16 queueing and route reconstruction before any further vType tuning.
