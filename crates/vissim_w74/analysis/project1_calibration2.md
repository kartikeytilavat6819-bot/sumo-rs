# Project1 calibration 2: runtime-parameter tuning, `vissimW74FullModel` vs `vissimW74` secure-gap

Date: 2026-12-01. Reference: `vissim_ref_60_nosig.csv` (VISSIM, 60 s, signals off, 0.1 s rows, 17 vehicles).
Follows `project1_calibration.md`. No Rust code was changed and nothing was rebuilt.

## Setup

- Binary: existing `C:\Users\karti\sumo-rs-target\debug\sumo.exe` (built 21:34, after the
  `vissimW74FullModel` commit). Network: `project1_sumo/Project1.net.xml`. Routes: the
  `Project1.rou.xml` route distributions from `tools/vissim/build_scenario.py`.
- **Change from calibration 1:** `--step-length 0.1` works in this binary, so SUMO now runs at
  0.1 s and is compared against every VISSIM row, not just the whole seconds (about 10× more overlap samples).
- Same metric as before: for each link and each 0.1 s step where both sims have a vehicle on it,
  error = SUMO link-mean speed − VISSIM link-mean speed (mph). Per-link MAE, then the mean over
  links that overlap. SUMO `:` internal lanes and VISSIM connectors (≥10000) are excluded.
  `--collision.action warn` is used so that collisions get counted and the vehicle is not teleported.
- Script: `opencode/cal2/cal2.py` (sweep and scoring). Raw results: `opencode/cal2/{grid,grid2,conf,extreme}.json`.
- Demand variants:
  - `flow`: the `build_scenario.py` flows, about 25 insertions per 60 s.
  - `matched`: 17 explicit vehicles at VISSIM's first-seen time on each input link, `departSpeed="max"`,
    with routes drawn from the same distributions.

## Sweeps (all × seeds)

| Sweep | Configs | Seeds | Result |
|---|---|---|---|
| W74 `w74ax` {1.5,2,2.5} × `w74bxAdd` {1.5,2,2.5,3} × `w74bxMult` {2,3,4}, both models × both demands | 144 | 3 | **secure-gap: bit-identical for every value.** FullModel: changes of ≤0.03 mph. |
| Extreme W74 values (`ax` 0.5/10, `bxAdd` 0.5/10, `bxMult` 0.5/15) | 16 | 1 | Same: no effect in secure mode. |
| vType `speedFactor` {default, 0.9, 1.0} × Wiedemann `security` {0.5, 0, 1} × `estimation` {0.5, 0, 1} × `accel` {2.6, 1.5, 3.5}, both models × both demands | 324 | 3 | Small gains (below). |
| Top 4 vType variants × both models, `flow` demand | 8 | 10 | Confirmation run (table below). |

## Results (`flow` demand, 10 seeds, mean ± sd over seeds)

| Model / vType | mean link MAE | pooled MAE | network mean (VISSIM 23.93) | collisions (runs) | emergency brakes |
|---|---:|---:|---:|---:|---:|
| secure, default | 9.50 ± 1.17 | 9.90 | 22.16 | 0 (0/10) | 4 |
| **secure, `security=1 accel=3.5`** | **9.06 ± 1.00** | 10.10 | 22.53 | **0 (0/10)** | 4 |
| secure, `accel=3.5` | 9.24 ± 1.09 | 10.03 | 23.19 | 0 (0/10) | 4 |
| secure, `security=1` | 9.76 ± 1.54 | 10.77 | 20.79 | 0 (0/10) | 4 |
| FullModel, default | 8.90 ± 0.98 | 9.37 | 22.23 | 2 (2/10) | 14 |
| FullModel, `security=1 accel=3.5` | 8.56 ± 0.99 | 9.32 | 22.94 | 1 (1/10) | 11 |
| FullModel, `accel=3.5` | 8.58 ± 1.01 | 9.34 | 23.28 | 1 (1/10) | 7 |
| FullModel, `security=1` | 9.06 ± 1.03 | 9.61 | 21.61 | 4 (2/10) | 24 |

`matched` demand (3 seeds) is worse for every config: secure 12.77 at default and 10.48 at best
(`speedFactor=0.9 security=0`). FullModel is 10.41 at default and 9.88 at best, and **every** FullModel/matched
config collides (6–8 collisions per 3 seeds). With only 17 vehicles, the gaps between insertions are
too short for this network: the vehicles pile up on links 6 and 17.

## Per-link MAE (mph, `flow`, mean over the seeds that overlap; the overlap seed count is in brackets)

| Link | VISSIM mean | secure default | secure tuned | FM default | FM tuned | overlap steps/seed (secure tuned) | SUMO mean (secure tuned) |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 4  | 23.21 | 10.04 (10) | 10.53 (10) | 10.13 (10) | 10.29 (10) | 50 | 28.49 |
| 5  | 24.92 | 6.87 (10)  | 6.97 (10)  | 6.96 (10)  | 6.93 (10)  | 53 | 30.25 |
| 6  | 33.15 | 12.10 (10) | 12.18 (10) | 8.96 (10)  | 9.00 (10)  | 31 | 23.91 |
| 7  | 10.68 | 19.64 (10) | 20.99 (10) | 19.62 (10) | 20.89 (10) | 48 | 30.95 |
| 8  | 32.62 | 7.09 (10)  | 7.26 (10)  | 4.88 (10)  | 4.89 (10)  | 13 | 27.88 |
| 9  | 33.28 | 7.22 (10)  | 5.99 (10)  | 5.77 (10)  | 5.39 (10)  | 14 | 27.29 |
| 10 | 33.12 | 9.48 (10)  | 9.28 (10)  | 8.59 (10)  | 8.59 (10)  | 4  | 27.51 |
| 11 | 33.05 | 5.63 (7)   | 3.64 (8)   | 5.63 (7)   | 3.52 (8)   | 19 | 31.37 |
| 13 | 32.46 | 4.99 (10)  | 4.47 (10)  | 5.42 (10)  | 5.35 (10)  | 17 | 34.61 |
| 14 | 29.02 | 4.10 (9)   | 3.30 (9)   | 4.41 (9)   | 3.34 (9)   | 31 | 32.02 |
| 15 | 29.57 | 32.09 (2)  | 30.71 (1)  | 32.09 (2)  | 30.71 (1)  | 4  | 2.57  |
| 16 | 24.69 | 21.63 (6)  | 21.88 (5)  | 21.84 (6)  | 21.98 (6)  | 8  | 5.51  |
| 17 | 22.53 | 10.29 (10) | 10.35 (10) | 10.59 (10) | 10.27 (10) | 23 | 10.08 |
| 18 | 31.26 | 4.89 (6)   | 4.46 (6)   | 2.83 (6)   | 2.86 (6)   | 4  | 31.22 |
| 23 | 29.62 | 5.99 (10)  | 6.23 (10)  | 6.40 (10)  | 6.37 (10)  | 62 | 34.58 |
| 2, 3 | 30.96 / 23.93 | – | – | – | – | 0 | 30.65 / 3.15 |
| 12, 21, 22 | 17.41 / 23.36 / 27.89 | – | – | – | – | 0 | no SUMO vehicle |
| 19, 20 | not a VISSIM link | – | – | – | – | – | 4.61 / 2.80 |

## Warnings

- **The W74 params are inert in secure-gap mode.** `w74ax`/`w74bxAdd`/`w74bxMult` only feed
  `MSCFModel_Wiedemann::get_secure_gap` (`mscf_model_wiedemann.rs:546`), and nothing changes even at
  extreme values. So either that gap never binds on this sparse network, or the secure-gap override isn't
  reached through dispatch. This needs a code check, which was out of scope here. Calibrating W74 secure-gap
  through these params on Project1 is currently meaningless.
- **FullModel still collides**, like it did in calibration 1, on lane `19_0` (gap −0.50 to −0.53 m, flow_10.x)
  and with `security=1` also on `6_0`. Over 10 seeds that is 1–2 collisions per config and 7–24
  emergency brakes at 9 m/s² (mostly on `6_0`, `17_0`). Secure-gap: 0 collisions, 4 emergency brakes on `17_0`/`16_0`.
- The tuning gains are smaller than the seed noise: −0.44 mph against sd ≈ 1.0. Treat the "best" config as
  "not worse", not as a proven improvement.
- The dominant errors don't come from car-following. On link 7, VISSIM averages 10.7 mph against SUMO's
  31 (priority/conflict yielding that SUMO doesn't reproduce). On links 15/16, SUMO queues at 2–5 mph
  against VISSIM's 25–30. Links 12/21/22 never get a SUMO vehicle (route reconstruction).
  Demand is 27 SUMO vehicles against 17 in VISSIM.
- The VISSIM CSV `No` column isn't a stable vehicle id: per-`No` link sequences jump across the network.
  Matched demand therefore uses only the first-seen time and link per `No`.
- `SUMO_HOME is not set properly, disabling XML validation` appears on every run (harmless).
  In `matched` demand with a fixed `departSpeed`, the link-10 vehicles fail with "slow lane ahead",
  which is why `departSpeed="max"` is used there.

## Best configuration

Use **secure-gap, `flow` demand, vType `security="1" accel="3.5"`, step 0.1 s**. It has the lowest MAE
with no collisions in 10/10 seeds: 9.06 against 9.50 at default (−4.6%).

- Files: `project1_sumo/Project1_cal2_best.rou.xml` and `Project1_cal2_best.sumocfg` (includes
  `<step-length value="0.1"/>`). Seed 1 gives a mean link MAE of 8.53 on 13 links.
- FullModel with the same vType is lower (8.56) but collides in 1 of 10 seeds. Keep it experimental until
  its acceleration is capped by the SUMO safe speed (see calibration 1).
- Next leverage: fix link 7 yielding, the link 15/16 queueing and the missing routes before any more parameter tuning.
