# Project1 per-vehicle trajectory comparison: VISSIM 2025 vs SUMO-rs (signals off, seeds 1–3)

Date: 2026-12-02. This is measurement only. Nothing was tuned, no Rust was edited, and nothing was committed.
The reference is the per-vehicle VISSIM data described in `vissim_reference_runs.md`.

## Setup

- **VISSIM:** `%TEMP%\opencode\vissim_ref\nosig_seed{1,2,3}_traj.csv` (signals off, 0.1 s rows, recorded for t = 30.1–330).
  Vehicle id = `(veh_no, entry_time)`.
- **SUMO:** the shared debug `sumo.exe` (built 2026-12-02 07:24), frozen as `%TEMP%\opencode\traj_cmp\sumo.exe`.
  Network is `project1_sumo/Project1.net.xml`, which has no TLS, so it matches the nosig runs. Demand is
  `project1_sumo/Project1.rou.xml` (`flow`, post-structural-fix routes) with `end="60"` changed to `end="330"`; that
  change exists only in the scratch copy `traj_cmp/run.rou.xml`. The rest of the run: `-b 0 -e 330 --step-length 0.1 --seed N
  --collision.action warn`. Result: 0 collisions, and 1 emergency brake per seed (all on `17_0`).
- **Script:** `%TEMP%\opencode\traj_cmp\compare.py [tol_s]` (stdlib only). Output is in `out_tol{2,5,10}.txt`.
- **Window:** only vehicles that enter in [30.1, 300] s, so that VISSIM has their whole trajectory and 30 s remain
  for them to exit. All quantities are in project units: ft, mph, s. SUMO values are converted from m and m/s.
- **Matching:** both sims must have the same entry link (SUMO first edge = VISSIM `entry_link`). Pairs are then
  assigned greedily one-to-one by smallest |entry-time difference|, up to a tolerance. Ids cannot be matched across
  sims, and route choice is random in each sim independently, so the "same exit link" subset is reported separately.
- **Position:** distance travelled since entry, s(τ) = Σ v·Δt, compared at equal time since entry τ for as long as
  both vehicles are in the network. It is computed the same way in both sims and does not need a link-length mapping.

## Matching rate

| tolerance | VISSIM vehicles (s1/s2/s3) | SUMO vehicles | matched | % of VISSIM | % of SUMO |
|---|---|---|---|---:|---:|
| 2 s | 119/117/117 | 114/114/114 | 38/43/37 | 33.4 | 34.5 |
| **5 s (primary)** | 119/117/117 | 114/114/114 | 77/73/74 | **63.5** | **65.5** |
| 10 s | 119/117/117 | 114/114/114 | 92/83/86 | 73.9 | 76.3 |

At 5 s, the mean |entry Δt| is 2.08 s (sd 1.40). The matched pair also leaves by the same exit link in 121 of
224 cases (54 %). The error numbers below barely change between 2, 5 and 10 s (see the out files), so they are
not an artefact of loose matching.

## Per-vehicle trajectory error (5 s tolerance, pooled over 3 seeds; one RMSE per pair, then mean/median over pairs)

| metric | all pairs (n=224) | same exit link (n=121) |
|---|---|---|
| position RMSE, distance since entry [ft] | mean 118.5, median 67.8, sd 129.4 | mean 93.4, median 53.4, sd 112.7 |
| speed RMSE [mph] | mean 12.9, median 11.2, sd 6.2 | mean 11.6, median 10.0, sd 5.4 |
| mean speed bias VISSIM − SUMO [mph] | +8.0 (sd 7.0) | +7.0 (sd 6.3) |
| time to end, SUMO − VISSIM [s] | **mean −23.0, median −19.4, sd 18.9** | mean −24.9, median −19.3, sd 20.2 |
| time to end, VISSIM / SUMO [s] | 34.3 / 11.3 | 35.2 / 10.3 |

Over the whole population, not only matched vehicles (entry 30.1–300, exited before 329.5 s):

- Travel time: VISSIM 34.8 s (median 29.3, n=353) vs SUMO **11.7 s** (median 9.6, n=342). The ratio is 2.98.
- Vehicle-seconds in the network for t ≥ 30.1: VISSIM 4676/4616/4463 vs SUMO 1386/1381/1625. The ratio is 3.1.
- Share of samples below 0.5 mph: VISSIM 0.131 vs SUMO 0.116. The share is similar, but the stops happen in different places (see below).

## Headway distributions [s] (pooled over seeds; all vehicles)

| | n | mean | sd | p10 | p90 |
|---|---:|---:|---:|---:|---:|
| entry headways, VISSIM | 413 | 8.94 | 8.32 | 1.44 | 19.50 |
| entry headways, SUMO | 408 | 9.61 | **0.88** | 8.40 | 10.70 |
| mid-link cross-section, VISSIM | 1636 | 10.07 | 12.74 | 1.73 | 21.48 |
| mid-link cross-section, SUMO | 1574 | 10.54 | 9.55 | 4.14 | 16.89 |

- **Entry headway** is the gap between successive entries on each entry link.
- **Mid-link cross-section headway:** for each (link, lane) present in both sims (20–21 per seed), the
  interpolated passage times at half the link's length. VISSIM link length is taken as the max `pos` observed; SUMO
  link length is taken as the lane length.
- **Arrival process:** VISSIM's arrivals are random (sd ≈ mean, the exponential shape). SUMO's `vehsPerHour` flow
  inserts at an almost fixed spacing. This is the second-largest difference, and it is what caps the matching
  rate: a regular stream cannot pair one-to-one with a Poisson stream inside a few seconds. Downstream, merging
  spreads SUMO's headways out, but SUMO still has far fewer short (<2 s) headways (p10 4.1 vs 1.7 s).

## Largest systematic difference: the SUMO network is 3.28× too short

This is the cause of the time-to-end gap: −23 s per vehicle, with SUMO trips about 3× shorter.

Evidence (`compare.py` link-length table and direct checks):

1. **Every link is about 0.3048× shorter in SUMO.** Each SUMO lane length (converted to ft) is 0.24–0.32× the
   VISSIM max `pos` on the same link (e.g. link 13: SUMO 31.55 m = 103.5 ft vs VISSIM 336.3 ft; link 11: 118.5 vs 436.4 ft).
   The ratio is lower on the shortest links, where netconvert also trims edges at junctions.
2. **Units.** VISSIM `pos` is in ft: Δpos/Δt = 1.4667 × speed in mph, exactly. VISSIM `x/y` (`CoordFront`)
   are in **metres**, though: |Δxy|/Δpos has a median of 0.30483. So the statement "x/y = CoordFront in ft" in
   `vissim_reference_runs.md` is wrong; those columns are metres. VISSIM's network spans 305 × 291 m, while
   SUMO's FCD spans 92 × 88 m.
3. **Source file.** In `D:\PROJECT1VISSIM\Project1.inpx`, the link 13 polyline is 103.50 file units long, which
   equals 339.6 ft only if the units are metres. That agrees with VISSIM's 336 ft. The file declares
   `unitLenShort="FEET"`, but that is a display unit: the `.inpx` stores its geometry in metres.
4. **Mechanism in code.** `crates/sumo_core/src/netimport/vissim/ni_importer_vissim.rs:671-680` reads
   `unitLenShort` and sets `length_factor = vissim_unit_to_meters("FEET") = 0.3048`. Lines 2832, 2869 and
   3029-3030 then multiply every link point and connector position by it, converting metres that are already
   metres a second time. 103.50 m × 0.3048 = 31.55 m, which is exactly SUMO's edge 13. The C++
   `NIImporter_Vissim.cpp` has no such unit handling (0 matches for `unitLen`), so this conversion is a Rust-side
   addition and not part of the port.

**Consequences in the data:**

- Speeds are not scaled. SUMO lanes run at 16.11 m/s ≈ 36 mph, and free-link speeds match VISSIM within about 3 mph
  (e.g. link 13: 32.3 vs 31.8 mph). Vehicles therefore cross a network that is 1/3.28 the size in about 1/3 of the time.
- Junction geometry is squeezed. SUMO's queues form on the 9–23 ft stubs (links 3, 15, 19, 20 have stopped-shares of
  0.77–0.82, against 0 in VISSIM). SUMO internal lanes carry 1324 veh-s. VISSIM's queues are on links 7, 11 and 16 and
  on its connectors (stopped-share 0.19–0.45). This is why SUMO comes out slower in speed (bias +8 mph) even though
  its trips are 3× shorter.
- Every earlier link-mean-speed calibration (`project1_calibration*.md`, `project1_structural_fix.md`) compared
  speeds on a network with the wrong geometry. The W74 parameters being inert in those runs is consistent with
  this: following distances on 30 m links rarely bind.

## Other differences seen (smaller, not investigated further)

- VISSIM has a vehicle-type mix: by sample share in seed 1, type 100 is 84 %, 190 is 6 %, 200 is 5 % and 300 is 4 %.
  SUMO runs a single `vissimCar` vType.
- VISSIM admitted fewer vehicles on input link 5 than its 426 veh/h would give (33 vs about 39 in seed 1). SUMO
  inserts the full rate.
- Route agreement among matched pairs is 54 %. That is the level expected when both sims draw routes from the
  same distribution independently.

## Not done

- Signals-on runs: the SUMO net has no TLS, so they are not comparable.
- A comparison on a re-imported, correctly scaled net, which is where the corrected numbers would come from.
- Lane-level or per-OD breakdowns.
