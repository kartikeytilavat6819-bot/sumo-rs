# Project1 nosig replay: VISSIM's own departures in SUMO, per vehicle

Date: 2026-12-02. This is measurement only: no Rust edits, no commits, and `tools/vissim/build_scenario.py`, `p1demand` and
`project1_sumo` were not touched. Brief 81 compares car following under independent Poisson demand. This run removes
the demand difference instead: every VISSIM nosig vehicle is inserted in SUMO at its own entry time, link, lane and speed.

## Setup

- **Scratch dir:** `%TEMP%\opencode\replay_nosig\` (`run.py` → `res.json`, `agg.py` → `agg.txt`, `runs\rou_*.xml`).
  Frozen inputs: `%TEMP%\opencode\p1demand\frozen\{sumo.exe, net.xml, after.rou.xml}`.
- **Demand (per VISSIM seed 1/2/3):** one SUMO vehicle per VISSIM vehicle in `vissim_ref\nosig_seed{s}_traj.csv`, 140/142/137
  vehicles without type 300. `id` = `veh_no`, `depart` = `entry_time`, `departLane` = `entry_lane` − 1 (all are lane 1, so 0),
  vType `vissim_{100,190,200}_50` from `after.rou.xml`.
  - Entered at or after 30.1 s (388 vehicles): `<vehicle>` with an explicit route, and `departSpeed` = the speed of the first
    sample. The first sample is always at t = `entry_time`.
  - Entered before 30.1 s (10/10/11 vehicles): `<trip from=entry_link to=… via=observed links>`, and `departSpeed` = `des_speed`.
  - Route = the `after.rou.xml` route from the entry link that contains the links the vehicle visits, in order. For a vehicle still in
    the network at 330 s whose prefix fits more than one route, I took the most probable route. This only affects where it goes after 330 s.
  - The two PT buses come unchanged from `after.rou.xml` (`pt_2_0` at 20.0 s on link 5, `pt_1_0` at 30.0 s on link 23). VISSIM type 300 is skipped.
- **Models:** `sg` = `vissimW74=true` (`after.rou.xml` vTypes). `fm` = the same vTypes plus `vissimW74FullModel=true` on all 5.
- **Runs:** `-b 0 -e 330 --step-length 0.1 --seed {1,2,3} --collision.action warn --fcd-output`. SUMO seed s replays VISSIM seed s.
- **Extra variant (not in the brief), `*_pin`:** the same demand plus a per-vehicle `speedFactor` = `des_speed` / 16.11 m/s (all lanes
  have that speed limit). The brief's runs draw speedFactor from `normc(0.9138,0.0498,…)`, so the desired speed differs from VISSIM's
  per vehicle. `pin` shows how much of the remaining error is due to that draw.
- **Metrics** (t = 30.1–330, mph):
  - Link MAE: calibration-4 `profile()`/`pair()` copied verbatim. Pairing is SUMO replay s vs VISSIM s ("matched", 3 pairs). For
    comparison with the Poisson 5.82, which pairs 10 SUMO seeds × 3 VISSIM seeds, the table also gives all 9 replay×VISSIM pairs.
  - Insertion: the first FCD time minus `entry_time`, over all 419 replayed vehicles.
  - Link travel time: per (vehicle, link), last − first sample + 0.1 s, counted only when both visits lie fully inside the window.
    Connectors and internal lanes are excluded. 1757 common (vehicle, link) visits.
  - Speed RMSE: over common (vehicle, t) samples (116k), per vehicle and pooled. Per link it is grouped by the VISSIM link of the sample.

## Results (3 seeds)

| | **secure-gap** | **FullModel** | sg + pinned speedFactor | fm + pinned speedFactor | Poisson demand (`project1_demand.md`, sg) |
|---|---:|---:|---:|---:|---:|
| inserted within 0.5 s of `entry_time` | **95.2 %** (399/419) | **96.2 %** (403/419) | 94.7 % | 95.7 % | – |
| never inserted (depart 330.0 / 329.5, end of run) | 2 | 2 | 2 | 2 | – |
| late > 0.5 s: n, max | 18, 3.5 s | 14, 3.5 s | 20, 3.5 s | 16, 3.5 s | – |
| **mean link MAE, matched seed** (s1/s2/s3) | **4.25** (4.12/4.66/3.96) | **3.94** (4.03/4.13/3.68) | 3.73 | 3.48 | – |
| mean link MAE, all 9 replay×VISSIM pairs | 5.14 | 4.75 | 4.83 | 4.43 | **5.82** (30 pairs) |
| link travel-time error SUMO − VISSIM: mean / median [s] | −0.11 / −0.20 | −0.27 / −0.20 | −0.04 / 0.00 | −0.17 / −0.10 | – |
| \|tt error\| median / p90 [s] | **0.40 / 2.50** | **0.40 / 2.10** | 0.40 / 2.30 | 0.30 / 2.00 | – |
| speed RMSE per vehicle: median / p90 | **6.61 / 12.08** | **6.61 / 12.44** | 6.57 / 10.85 | 6.44 / 11.54 | – |
| speed RMSE pooled (bias SUMO − VISSIM) | 8.03 (+1.42) | 8.21 (+1.34) | 7.58 (+1.17) | 7.81 (+0.97) | – |
| collisions (per seed) | **17** (6/7/4) | **17** (6/6/5) | 17 | 21 | 87 in 10 runs |
| collision lanes | 11_0 7, 7_0 6, 4_0 2, 14_0 2 | 11_0 9, 7_0 5, 4_0 2, 14_0 1 | | | 11_0, 4_0, 7_0, 14_0 |
| emergency brakes | 31 | 43 | 33 | 45 | 159 in 10 runs |

Reading:

- **Insertion meets the ≥ 95 % target in both models** (95.2 / 96.2 %). The two missing vehicles depart at 330.0 s and 329.5 s, so the run ends
  before they can enter. The late ones are held back by a leader up to 3.5 s.
- **Replaying VISSIM's arrivals removes most of the metric's noise.** The matched-seed link MAE is **4.25 (sg) / 3.94 (fm)**, against 5.82
  under Poisson demand. That is at VISSIM's own seed-vs-seed floor (4.12), and FullModel is now below it. Pairing the same replays with the
  *other* VISSIM seeds gives 5.14 / 4.75, so about 0.9 mph of the gap to 5.82 is arrival timing. The rest comes from replaying the true counts and types.
- **FullModel is better than secure-gap on every aggregate except speed RMSE p90** (link MAE −0.31, tt p90 2.10 vs 2.50 s). Most of the gain is on
  link 6 (MAE 7.35 → 5.38), 16 (5.89 → 4.06), 19 (4.47 → 3.30) and 23 (3.10 → 2.39). FullModel brakes harder: 43 vs 31 emergency brakes.
- **Per-vehicle desired speed is worth about 0.5 mph of link MAE** (`pin`: 4.25 → 3.73, 3.94 → 3.48). It leaves the travel-time tail almost unchanged.
- **Collisions** drop to 5.7 per run (Poisson: 8.7 per run). They are still all on node-1 exit lanes: the junction issue, not following.

### Per-vehicle link travel time by link (secure-gap; FullModel in brackets)

| link | n | VISSIM median tt [s] | mean error [s] | \|error\| median | \|error\| p90 |
|---|---:|---:|---:|---:|---:|
| 16 | 82 | 1.7 | +3.27 (+2.86) | 0.50 (0.40) | **19.8 (9.4)** |
| 6 | 98 | 4.6 | +4.12 (+2.75) | 0.40 (0.30) | **14.7 (8.1)** |
| 11 | 107 | 10.4 | −2.03 (−2.07) | 1.40 (1.10) | 6.3 (6.4) |
| 7 | 70 | 8.9 | −2.52 (−2.05) | 1.20 (1.20) | 4.5 (5.1) |
| 12 | 125 | 4.0 | **−1.75 (−1.79)** | 1.40 (1.50) | 2.8 (2.9) |
| 22 | 73 | 8.3 | −1.72 (−1.83) | 1.40 (1.40) | 3.2 (3.6) |
| 4 | 121 | 5.2 | −1.25 (−1.07) | 1.10 (1.20) | 2.8 (2.9) |
| 17, 14, 23, 21, 3, 10, 15, 13, 5, 18, 20, 9, 8, 2, 19 (fm) | | | within ±0.7 | ≤ 0.8 | ≤ 2.7 |

The entry and feeder links (13, 5, 10, 23, 2, 8, 9) match to a median of 0.1–0.4 s, so the replay starts the vehicles right.
The **6/16 tails are a queue-location artefact, not following.** Example: seed 2, vehicle 25 waits behind bus `pt_1_0`, which dwells at the
start of link 11. In VISSIM it waits on connector 10013 (67.8 → 122.9 s) and spends 2.1 s on link 16. In SUMO the node-1 internal lane is short,
so the queue backs onto link 16 (69.0 → 130.0 s) and the vehicle enters link 11 at 145.2 s. Both simulators hold it for about the same time, but
the time is booked to different links. SUMO's bus also enters 8 s later than VISSIM's (30.0 vs 22.0 s on link 23): this run keeps the frozen
`after.rou.xml` buses, while VISSIM's bus entry times vary by seed (link 23: 48.6 / 22.0 / 32.5 s).

### Per-vehicle speed error by VISSIM link (pooled common samples, secure-gap; FullModel in brackets)

| link | samples | bias SUMO − VISSIM [mph] | RMSE [mph] |
|---|---:|---:|---:|
| **12** | 3949 | **+9.5 (+9.8)** | **12.2 (12.5)** |
| 11 | 11272 | −3.1 (−3.3) | 12.0 (13.0) |
| 22 | 3300 | +8.1 (+7.8) | 9.6 (9.9) |
| 4 | 6696 | +4.0 (+3.5) | 8.8 (9.7) |
| 7 | 8324 | +3.8 (+1.7) | 8.7 (9.4) |
| 6 | 4702 | −3.4 (−2.0) | 8.8 (6.5) |
| connectors / internal | 37797 | +2.6 (+2.4) | 8.0 (8.1) |
| 13, 5, 9, 10, 2, 8 | | within ±0.8 | 1.6–3.4 |

## Largest remaining per-vehicle error: speed on link 12 (SUMO +9.5 mph, −1.75 s per vehicle)

Link 12 has the largest systematic per-vehicle error in both models:
- speed bias **+9.5 mph** (sg) / **+9.8 mph** (fm), RMSE 12.2 / 12.5 mph;
- per-vehicle travel time −1.75 / −1.79 s, against VISSIM's 4.0 s median (−44 %);
- link MAE 11.30 / 11.92 mph, the highest of all links (next: 21 at 7.7, 6 at 7.4 in sg).

It is the same in both models and survives the exact replay, so it is not car following. It agrees with `trajectory_comparison_truescale.md`:
VISSIM brakes for the curve on connector 10023 (`radiusEffect="BRAKE"`, 8.9–12.1 m radii), and the importer drops curve speeds.
Link 22 (+8.1 mph) is probably the same mechanism at the link 7 → 22 connector, but I did not check its radii.

The largest error that **does** depend on the model is the travel-time tail on links 16/6 (p90 19.8 / 14.7 s sg, 9.4 / 8.1 s fm). As shown
above, that is queue placement at the bus stop on link 11 plus the bus entry time, not following. The tail of link 11 itself
(−2.0 s, speed RMSE 12–13 mph) is the node-1 merge, where all collisions are.

## Caveats

- `departPos` is SUMO's default (`base`). VISSIM's first sample has the front at 0–5 ft, so SUMO starts each vehicle about one vehicle length
  further on (≈ 0.3 s on the entry link).
- The PT buses use `after.rou.xml`'s fixed 20.0 / 30.0 s departures rather than VISSIM's per-seed times (see above). This is what the brief prescribes,
  but it contributes to the link 6/16/11 error.
- 3 seeds only. Lane-change counts are not compared: every VISSIM sample is on lane 1.
