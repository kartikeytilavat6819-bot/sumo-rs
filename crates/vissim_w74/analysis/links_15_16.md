# Project1 links 15 and 16: counts, cause, fix

Date: 2026-12-02. Changed `tools/vissim/build_scenario.py` only (vType `speedFactor` from the `.inpx`). No Rust changed,
nothing committed.

## Setup

- Net: `project1_sumo/Project1.net.xml` as produced by `build_scenario.py` (length fix, node 1 unregulated). It is identical to
  calibration 4's frozen `corr.net.xml` except for the timestamp line.
- Binary: shared debug `sumo.exe` (md5 `ac7b872a…`, the same as `cal4/sumo.exe`). Secure-gap vType (`vissimW74=true`).
- Runs: seeds 1–10, `-b 0 -e 330 --step-length 0.1 --collision.action warn`, flows extended to `end=330`, plus both PT buses.
- Reference: `vissim_ref/nosig_seed{1,2,3}_traj.csv`, t = 30.1–330. The metric is calibration 4's: per-link MAE of the
  link-mean speed over the overlapping 0.1 s steps, 10 SUMO × 3 VISSIM seeds = 30 pairs. Connectors and internal lanes are excluded.
  A vehicle is identified as (`veh_no`, `entry_time`) in VISSIM and by `id` in SUMO.
- Scripts and output: `%TEMP%\opencode\l1516\` (`vis.py` VISSIM counts, `run.py` 10-seed metric, `prof.py` 30 s speed bins,
  `bus.py` bus dwell and queue timing, `{before,A,B,after}.{rou.xml,txt,json}`).
- The "before" run reproduces calibration 4 exactly (mean 6.89, link 15 7.40, link 16 8.98). The 32.09/21.63 mph values
  (2 and 6 seeds) in `project1_structural_fix.md` came from the 0.3048×-short net and the 60 s / 17-row reference. On the
  corrected net and the 300 s reference, links 15 and 16 are no longer the worst links: 12, 17 and 19 are.

## 1. Who reaches links 15 and 16

| | link 15 VISSIM s1/s2/s3 | link 15 SUMO (10 seeds) | link 16 VISSIM s1/s2/s3 | link 16 SUMO (10 seeds) |
|---|---|---|---|---|
| vehicles in 30–330 s | 7 / 4 / 6 (mean 5.7) | 3–9 (mean 5.3) | 30 / 32 / 23 (mean 28.3) | 25–30 (mean 28.2) |
| from input | 23 only | 23 only (`r_23_3`) | 23 only | 23 only (`r_23_1`, `r_23_2`) |
| mean speed, mph | 26.6 / 30.6 / 30.7 | 33.0 (26.4–37.9) | 6.8 / 16.6 / 27.6 | 10.8 (7.2–20.4) |
| share of samples < 0.5 mph | 0 / 0 / 0 | 0 | 0.61 / 0.26 / 0 | 0.14 |

VISSIM entry times are spread over the whole window (e.g. link 15, seed 1: 74, 90, 157, 195, 281, 317, 328 s; link 16 every
5–30 s). SUMO looks the same. The split after link 6, 16 vs 15, is 85/17 vehicles in VISSIM (83 %/17 %) and 84 %/16 % in SUMO.
The route probabilities are 303/81, or 79 %/21 %, and the difference is within the noise of about 6 vehicles per run. **The counts match, so this is not a
demand or routing problem.** The speeds differ, and the two links differ for different reasons.

## 2. Cause

**Link 16: a queue behind the line-1 bus.** PT line 1 (`23 6 16 11`) dwells about 48 s at stop 1, which is at 1.95–14.14 m on
link 11, right after node 1. Link 11 is blocked, the 16→11 connector fills up, and the queue backs onto 16. Both sims show this
(30 s speed bins on 16: VISSIM s1 `25 19 3 0 13 27`, SUMO s1 `27 11 1 3 9 29`). Two differences remain:

1. **Blockage timing.** VISSIM samples the bus entry from `entryTmDistr` 30 = N(30 s, 10 s): 48.6 / 22.0 / 32.5 s, so the bus
   stops at 85.6–138.7 / 60.7–109.8 / 73.1–122.3 s. In seed 3 almost nobody arrives behind it, and link 16 never queues.
   SUMO always departs the bus at the mean (an existing `shortcut:` in `pt_lines`), so it stops at 62.5–110.5 s in every seed,
   with regular arrivals behind it. That alone makes VISSIM's link 16 vary from 6.8 to 27.6 mph between its own seeds: the
   VISSIM seed-vs-seed floor on link 16 is **10.00 mph**, and SUMO's 8.98 is already below it.
2. **Queue discharge (the model term).** After the bus leaves, the queue on 16 clears 10–11 s later in VISSIM (s1: bus leaves
   138.7 s, last vehicle under 1 mph at 149.7 s; s2: 109.8 → 120.2 s), and 14–20 s later in SUMO (110.5 → 124.8 / 131.5 s).
   SUMO's queue also spills onto link 6, which drops to 3–15 mph at 90–150 s, while VISSIM's link 6 stays above 20 mph.
   Queued SUMO vehicles creep at 0.1–2 m/s for about 20 s (FCD dump at t = 115–150 s). The term that controls this is SUMO's
   Wiedemann start-up from a queue, `MSCFModel_Wiedemann::fullspeed`:
   `accel = dx <= 2*abx ? MIN2(myMinAccel, bmax*(dx-abx)/abx) : bmax` with `myMinAccel = 0.2*myAccel` (0.52 m/s² at
   SUMO's default accel of 2.6), together with `following()` = ±`myMinAccel` while `dx < sdx`. So a vehicle leaving a queue
   accelerates at ≤ 0.52 m/s² until its gap has doubled. VISSIM W74 accelerates at its desired acceleration, 3.0 m/s² at 0 km/h
   (`desAccelerationFunction` 1). In secure-gap mode, following uses SUMO's C++ Wiedemann unchanged (the W74 params only
   reach `get_secure_gap`), so this is faithful C++ behaviour, not a port bug.

**Link 15: free-flow desired speed, not queueing.** Nobody stops on 15 in either sim. SUMO's lanes are 58 km/h (36.0 mph) and
the vType had SUMO's default `speedFactor` normc(1, 0.1), so the mean desired speed was 58 km/h. VISSIM composition 1 uses
desired-speed distribution 50, uniform 48–58 km/h, with a mean of 53 km/h (32.9 mph). SUMO was +3.7 mph on link 15, and +2–3 mph on
every free link. Link 15 also overlaps in only 9 of 30 pairs, because both sims put about 5 vehicles per run on a 25–30 m link,
about 2 s each.

## 3. Fix

`build_scenario.py` now gives `vissimCar` `speedFactor="normc(0.9138,0.0498,0.8276,1.0000)"`. A new `speed_factor()` computes
it from the `.inpx`: it takes the `desSpeedDistr` of the input's vehicle composition, computes the mean, sd and range of the
piecewise-linear CDF, and divides by `LANE_KMH = 58`, which is now also what `import_net` passes to `--vissim.default-speed`.
There are two `shortcut:` notes: the composition's first entry is used for the one shared car vType (all three Project1 types use
distribution 50), and uniform is approximated by a bounded normal with the same mean, sd and range, because the port's
`speedFactor` parses only `norm`/`normc`. The regenerated `Project1.rou.xml` differs from the old one only in this attribute.
The net is untouched (same md5).

For link 16's discharge term, I tested variant B: the same plus `accel="3.0"` (VISSIM's desired acceleration at 0 km/h, which raises
`myMinAccel` to 0.6). Mean MAE went from 5.40 to 5.35 and link 16 from 8.19 to 7.98, both well inside the pair sd of 0.7. I did not
adopt it. The start-up cap is structural in the C++ Wiedemann, and a vType value does not move it materially. Sampling the bus
entry per seed would match VISSIM's timing spread but would need per-seed route files; I left it as the existing shortcut.

## 4. Before / after (300 s, 10 SUMO seeds × 3 VISSIM seeds)

| | before | after |
|---|---:|---:|
| link 15 vehicles SUMO / VISSIM | 5.3 / 5.7 | 5.2 / 5.7 |
| link 15 mean speed SUMO / VISSIM, mph | 33.0 / 29.3 | 31.1 / 29.3 |
| **link 15 MAE** (pairs) | 7.40 (9/30) | **4.94** (9/30) |
| link 16 vehicles SUMO / VISSIM | 28.2 / 28.3 | 27.9 / 28.3 |
| link 16 mean speed SUMO / VISSIM, mph | 10.8 / 17.0 | 10.8 / 17.0 |
| **link 16 MAE** (pairs) | 8.98 (30/30) | **8.19** (30/30), VISSIM floor 10.00 |
| link 4 MAE | 7.36 | **5.90** |
| link 7 MAE | 5.01 | **4.38** |
| link 13 MAE | 4.56 | **2.39** |
| mean link MAE (sd over pairs) | 6.89 (0.68) | **5.40** (0.71) |
| collisions (10 runs) | 57 | 59 |

Links 4, 7 and 13 did not regress; they improved. Of the 22 links, 21 improved. Link 19 went from 10.41 to 10.79 (22 pairs), which
is within the noise. The collisions are still the node-1 merges described in calibration 4.

## Still open

- Link 16 discharge: the Wiedemann `myMinAccel` start-up cap (above). Only a W74 following law in the queue would change it,
  and calibration 4's FullModel did not (9.19 on link 16).
- Bus entry time: sample N(30, 10) per seed to reproduce VISSIM's spread of blockage times.
- Link 12 (13.09) and link 21 (7.10): connector curve speed (`radiusEffect="BRAKE"`), as in calibration 4.
