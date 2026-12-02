# Project1 calibration 4: re-run against the per-vehicle VISSIM reference

Date: 2026-12-02. Measurement only: no Rust edited, nothing tuned, nothing committed.

## Which network (read first)

**When this run started, `network_length_fix.md` did not exist**, so I used the *current* shared network
(`%TEMP%\opencode\project1_sumo\Project1.net.xml`), as instructed. That file was regenerated during the run
(10:56 and again at 10:58) by the uncommitted `tools/vissim/build_scenario.py` change in this worktree.
`network_length_fix.md` appeared at 11:00. The net it describes is **byte-identical** to the copy I froze and ran
(md5 `1d63771f…`), so these results *are* on the corrected network. The fix imports a copy of the `.inpx` that declares
`unitLenShort="METERS"`. Lane lengths, checked against VISSIM: 15 of 22 SUMO lanes are within 3 % of the VISSIM link length (e.g. 13: 103.50 m vs 103.50 m), and the
rest differ by netconvert trimming at junctions (4: 0.83×, 15/16: 1.18×, 3: 0.93×). The fix is in a script, not in
`ni_importer_vissim.rs`, and it is not committed.

The previous, 3.28×-short net (with the same unregulated node 1) was kept by that script as `Project1_ft_scaled.net.xml`. I ran
both nets with the same binary and demand, so the geometry effect is measured directly.

To stop further edits changing results mid-run, all runs use frozen copies in `%TEMP%\opencode\cal4\frozen\`:
`corr.net.xml` (md5 `1d63771f…`), `corr.rou.xml` (`78cca913…`), `ft.net.xml` (`b50eeb78…`), `ft.rou.xml`.

## Setup

- Binary: shared debug `sumo.exe` built 2026-12-02 07:24 (md5 `ac7b872a…`, same as `traj_cmp/sumo.exe`), frozen as `cal4/sumo.exe`.
- Demand: the current `Project1.rou.xml`: 4 `flow`s (351/336/384/426 veh/h, `departSpeed=max`), with `end` changed from 60
  to 330 in the scratch copy only, plus the 2 PT buses with their 48 s stops on `7_0` and `11_0`. vType `vissimCar`, W74 params 2/2/3.
- Models: secure-gap (`vissimW74=true`) and FullModel (plus `vissimW74FullModel=true` on all three vTypes).
- Runs: seeds 1–10 × 2 models × 2 nets, `-b 0 -e 330 --step-length 0.1 --collision.action warn`.
- Reference: `vissim_ref\nosig_seed{1,2,3}_traj.csv` (VISSIM signals off, 0.1 s rows, t = 30.1–330). VISSIM connectors
  (link ≥ 10000) and SUMO internal lanes are excluded from link metrics, as in calibration 3.
- Metric (same definition as calibration 3, wider window): for each link and each 0.1 s step in [30.1, 330] where both
  sims have a vehicle on it, |SUMO link-mean speed − VISSIM link-mean speed| in mph; MAE per link, then the mean over the
  links that overlap. Every SUMO seed is compared with every VISSIM seed (30 pairs per model). "sd(seeds)" is the sd over
  the 10 SUMO seeds of each seed's mean over the 3 VISSIM seeds.
- Noise floor: the same metric between VISSIM seeds (6 ordered pairs) is **4.12 mph** (pooled 4.38). That is the error that
  random arrivals and route draws alone produce, and no SUMO setting can go below it under this metric.
- Scripts and raw output: `%TEMP%\opencode\cal4\cal4.py` (runs + per-link profiles), `agg4.py`, `cal4_{corr,ft}.json`,
  `agg_{corr,ft}.txt`, `vis_floor.json`. Calibration-3 protocol re-runs: `cal3_rerun.py` (+ `cal3_rerun_oldbin.py`), output in `rerun_{corr,ft,ft_oldbin}/r.json`.

## Headline (300 s window, 10 SUMO seeds × 3 VISSIM seeds)

| Net | Model | mean link MAE (sd pairs / sd seeds) | pooled MAE | network mean speed | collisions (runs) | emergency brakes | mean / median travel time |
|---|---|---|---:|---:|---:|---:|---|
| **corrected** | **secure-gap** | **6.89** (0.67 / 0.50) | 6.77 | 26.85 | 57 (10/10) | 132 | 31.2 / 23.4 s |
| **corrected** | **FullModel** | **6.70** (0.58 / 0.40) | 6.53 | 27.79 | 62 (10/10) | 143 | 31.2 / 23.4 s |
| 3.28× short | secure-gap | 8.22 (0.68 / 0.60) | 9.70 | 23.39 | 33 (10/10) | 134 | 9.8 / 7.8 s |
| 3.28× short | FullModel | 7.92 (0.62 / 0.54) | 9.26 | 23.70 | 36 (10/10) | 149 | 9.9 / 7.8 s |
| VISSIM (3 seeds) | – | floor 4.12 | 4.38 | 25.01 | – | – | 34.1 / 28.6 s |

- Correcting the geometry cuts the error by **1.33 mph (secure) / 1.22 mph (FullModel)**, about 2× the seed sd, and brings
  travel time from 0.29× to 0.92× of VISSIM. Most of what is left is the 4.12 mph noise floor: the excess over it is
  **2.77 mph** (secure) and **2.58 mph** (FullModel).
- FullModel vs secure: −0.19 mph, against a seed sd of 0.4–0.5. That is noise, and FullModel has more collisions and emergency brakes.

## Did the error drop versus calibration 3?

Calibration 3 used a 60 s window against `vissim_ref_60_nosig.csv` (17 VISSIM vehicles). I re-ran exactly that protocol
(`cal3.py` demand: flows only, no buses; 10 seeds) for a like-for-like answer:

| Protocol: calibration 3 (0–60 s) | secure MAE | FM MAE | secure col / EB | FM col / EB |
|---|---:|---:|---:|---:|
| calibration 3 (short net, node 1 priority, binary 12-01 22:45) | 9.50 ± 1.17 | 8.90 ± 0.98 | 0 / 4 | 2 / 17 |
| short net, node 1 unregulated, **old** binary | 7.04 ± 0.55 | 7.12 ± 0.57 | 6 / 22 | 7 / 31 |
| short net, node 1 unregulated, current binary | 7.04 ± 0.55 | 7.07 ± 0.55 | 6 / 22 | 6 / 25 |
| **corrected net**, node 1 unregulated, current binary | **8.36 ± 0.56** | **8.35 ± 0.59** | 4 / 13 | 4 / 18 |

- **Yes, it dropped, though not mainly because of the geometry.** On the 60 s protocol, the drop from 9.50 to 7.04 comes entirely from
  making node 1 `unregulated` (the all-PASSIVE conflict areas, committed in `1dec4e18b`). With the old binary the result is the
  same 7.04, so it is not a code change. Per link (60 s, secure), the queue at node 1 went away (6: 12.1 → 4.3, 16: 21.6 → 6.7,
  15: 32.1 → no overlap), and links 12/21 now overlap with low error (5.8/4.7), which pulls the mean down. Link 7 did not improve (19.6 → 23.7).
- On the 60 s window the corrected net scores *worse* (8.36) than the short one (7.04). The first 60 s are warm-up: on a
  network 3.28× longer, vehicles reach links 12 and 17 inside the window, and those links expose the curve-speed and
  merge errors below (60 s per-link MAE for link 12: 5.8 → 16.1, link 17: 6.4 → 15.6). The 60 s / 17-vehicle protocol is too
  small to rank geometry; **use the 300 s numbers above**: 9.50 → 6.89 (secure), 8.90 → 6.70 (FullModel).
- Collisions got worse: calibration 3 had 0 secure-gap collisions; now every run collides (see below).

## Per-link MAE (300 s, mph; overlap pairs out of 30 in brackets)

| Link | VISSIM mean | SUMO mean (secure / FM) | VISSIM seed-vs-seed floor | secure | FullModel | secure, short net | FM, short net |
|---:|---:|---|---:|---|---|---|---|
| 2  | 31.5 | 34.5 / 34.7 | 2.08 | 4.78 (30) | 4.65 (30) | 4.62 (30) | 4.56 (30) |
| 3  | 21.7 | 24.3 / 25.3 | 2.87 | 8.73 (2)  | 7.51 (2)  | 8.04 (2)  | 8.04 (2)  |
| 4  | 26.8 | 31.2 / 31.2 | 4.47 | 7.36 (30) | 7.44 (30) | 9.95 (30) | 9.81 (30) |
| 5  | 32.2 | 30.9 / 33.2 | 2.06 | 5.64 (30) | 4.74 (30) | 16.82 (30) | 13.62 (30) |
| 6  | 29.9 | 22.0 / 27.9 | 4.87 | 9.35 (30) | 7.54 (30) | 5.66 (30) | 5.67 (30) |
| 7  | 15.6 | 20.5 / 20.1 | 3.45 | 5.01 (30) | 4.85 (30) | 8.71 (30) | 8.70 (30) |
| 8  | 32.0 | 34.3 / 35.1 | 3.36 | 4.45 (30) | 4.09 (30) | 4.55 (30) | 3.26 (30) |
| 9  | 32.6 | 35.2 / 35.3 | 2.48 | 3.79 (30) | 3.79 (30) | 6.20 (30) | 5.88 (30) |
| 10 | 31.9 | 35.3 / 35.3 | 2.03 | 4.26 (30) | 4.26 (30) | 5.60 (30) | 5.56 (30) |
| 11 | 20.1 | 25.2 / 25.0 | 5.82 | 5.90 (30) | 5.91 (30) | 13.36 (30) | 13.33 (30) |
| 12 | 17.9 | 33.3 / 33.7 | 6.40 | **15.34** (30) | **15.79** (30) | 5.83 (30) | 5.93 (30) |
| 13 | 32.2 | 35.2 / 35.2 | 2.32 | 4.56 (30) | 4.56 (30) | 4.07 (30) | 3.97 (30) |
| 14 | 32.0 | 33.9 / 34.0 | 2.50 | 4.08 (30) | 4.06 (30) | 5.77 (30) | 5.83 (30) |
| 15 | 29.3 | 32.9 / 32.3 | 3.13 | 7.40 (9)  | 7.97 (10) | 7.22 (6)  | 7.19 (6)  |
| 16 | 17.0 | 10.8 / 12.0 | 10.00 | 8.98 (30) | 9.19 (30) | 16.67 (30) | 16.56 (30) |
| 17 | 22.9 | 16.4 / 18.2 | 7.89 | 11.15 (30) | 11.20 (30) | 11.99 (30) | 13.43 (30) |
| 18 | 31.9 | 33.9 / 34.5 | 2.28 | 4.48 (30) | 4.16 (30) | 8.65 (30) | 6.76 (30) |
| 19 | 27.5 | 21.0 / 26.3 | 4.25 | 10.41 (22) | 8.64 (23) | 8.32 (20) | 8.32 (20) |
| 20 | 26.8 | 33.7 / 33.6 | – (no overlap) | 5.49 (6) | 5.49 (6) | 4.36 (11) | 4.36 (12) |
| 21 | 23.8 | 32.8 / 32.8 | 4.17 | 9.21 (30) | 9.23 (30) | 5.10 (30) | 5.06 (30) |
| 22 | 25.3 | 31.6 / 32.0 | 4.97 | 8.15 (30) | 8.41 (30) | 10.60 (30) | 10.53 (30) |
| 23 | 31.7 | 32.8 / 33.8 | 3.66 | 5.24 (30) | 5.14 (30) | 5.35 (30) | 5.36 (30) |

Every link now overlaps (2, 3, 12, 21, 22 had none in calibration 3). Links 3, 15 and 20 have low overlap because they carry 2–6 vehicles per run.

## Collisions and emergency brakes

- Corrected net, 300 s: secure 57 collisions (10/10 runs), FullModel 62 (10/10). By lane, secure: `11_0` 38, `4_0` 9,
  `7_0` 7, `14_0` 3; FullModel: `11_0` 39, `7_0` 14, `4_0` 6, `14_0` 3. These are the four lanes leaving node 1.
- They are all merge collisions between streams from different approaches. Examples: `flow_23` (via 16) with `flow_10` (via 19)
  on `11_0`, 33 of 57; `flow_13`/`flow_5` on `4_0`. The gap is about −5 m, i.e. full overlap of a 5 m car. Node 1 is
  `unregulated` (all VISSIM conflict areas are PASSIVE), so SUMO lets two vehicles enter the same lane together. It is
  **independent of the car-following model** (same lanes, same counts ±10 % in both), and the short net shows the same pattern (33/36).
- Emergency brakes: secure 132, FullModel 143 per 10 runs, mostly on node 1 internal lanes (`:1_8_0` 33, `:1_1_0` 15,
  `:1_0_0` 12, `:1_5_0` 12 for secure) and `11_0` (19): the same unregulated merges.
- The FullModel collisions from calibration 3 on `19_0`/`6_0` do not appear any more (`6_0`: 2 brakes, 0 collisions).

## Where the residual error comes from

Split of the 300 s mean link MAE (corrected net), assigning each link's excess over its VISSIM seed-vs-seed floor to one class:

| Part | secure | FullModel | Links |
|---|---:|---:|---|
| Noise floor (random arrivals and route draws) | 4.14 | 4.14 | all |
| **Geometry / junction modelling** | **1.56** | **1.56** | 3, 4, 7, 12, 15, 16, 17, 19, 20, 21, 22 |
| **Car-following / driver** | **1.19** | **1.00** | 2, 5, 6, 8, 9, 10, 13, 14, 18, 23 |
| Route / demand, beyond the floor | ≈0 | ≈0 | 11 sits at its floor |
| Total | 6.89 | 6.70 | |

**Geometry (residual, after the length fix), about 1.6 mph:**
- *Curve speed on connectors.* Every VISSIM connector has `radiusEffect="BRAKE"`. VISSIM brakes hard on tight turns where SUMO's
  internal lanes allow much higher speed: 12→21 (VISSIM connector 10023, radius 8.9 m) runs at 12.0 mph in VISSIM, while SUMO's `:10_0_0`
  allows 27.9 mph. So SUMO is +15.4 mph on link 12 and +9.0 on link 21. The same pattern, smaller, holds downstream of 7→22 (radius 19.1, link 22: +6.3) and
  17→4 / 15→4 (radius 6.9 / 10.2, link 4: +4.4). Links 12 and 21 alone contribute about 0.8 mph of the mean.
- *Node 1 merges.* VISSIM queues on the merge connectors (16→11: 6.8 mph, 19→11: 7.3 mph, 17→7: 7.7 mph); SUMO queues upstream
  on 16 (10.8 vs 17.0 mph) and 17 (16.4 vs 22.9 mph) and goes through the merge faster (links 7, 11: about +5 mph). This, and all
  the collisions, come from converting PASSIVE conflict areas to an `unregulated` node. That is a junction-model choice, so I put it under
  network, not car-following.
- *Leftover length mismatch* from netconvert trimming at junctions (4: 0.83×, 15/16: 1.18×). This is small.

**Route / demand, about 4.1 mph, nearly all of it in the floor:**
- Arrivals: SUMO `vehsPerHour` inserts at an almost fixed spacing, while VISSIM inputs are `STOCHASTIC`. This, together with random route
  draws in each sim, is what the 4.12 mph VISSIM-vs-VISSIM floor measures. Using `period="exp(...)"`/Poisson insertion would change the shape of the error, but not the floor.
- Vehicle mix: VISSIM composition 1 is 93 % car, 5 % type 190, 2 % type 200 (HGV); SUMO runs only cars. Not separated here.
- Volumes per link match within noise, except input 10, which carries 36.3 vehicles per run in VISSIM against 28 in SUMO (both
  configured at 336 veh/h; 3 VISSIM seeds, so this is likely chance), and input 5 at 33.3 vs 38.
- PT: both sims run one bus per line inside the window (VISSIM departs every 480 s), so PT is not a material difference.

**Car-following / driver, about 1.0–1.2 mph:**
- *Desired speed, most of it.* On free links (2, 8, 9, 10, 13, 14, 18, 23) SUMO is +2.5 mph faster on average, because SUMO lanes are
  16.11 m/s (36.0 mph) with `speedFactor` 1.0 while VISSIM `des_speed` averages 32.7 mph. This is a vType input, not the following law,
  and it is the cheapest fix: a speedFactor or maxSpeed matched to VISSIM's desired-speed distribution.
- *Following in the approach queues.* This is the only place the two models differ: secure-gap is too slow on 6 (22.0 vs 29.9 mph) and 19
  (21.0 vs 27.5), while FullModel gets closer (27.9 and 26.3). That accounts for the 0.19 mph gap between them. It is within seed noise overall.
- The W74 gap params were not swept again: on this net they still only reach `get_secure_gap` (lane change and insertion), and
  calibration 3 showed them to be inert on Project1.

## Recommendations

1. Commit the length fix properly in `ni_importer_vissim.rs` (drop the `unitLenShort` scaling; the C++ has none), then remove the
   `.inpx`-patch shortcut in `build_scenario.py`.
2. Node 1: replace `unregulated` with a model that still serializes merges (e.g. zipper or priority on the merge links). This is
   what produces all the collisions and most of the node 1 queue misplacement.
3. Map VISSIM connector curvature (`radiusEffect="BRAKE"`, radius) to internal-lane speed, so that 12→21 and 7→22 slow down as in VISSIM.
4. Match desired speed to VISSIM (32.7 mph mean) via vType `speedFactor`/`speedDev`, and add the 7 % HGV mix.
5. Only then compare secure-gap and FullModel again. At present their difference (0.19 mph) is below the seed sd.
