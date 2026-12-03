# Project1 network length: the 3.28× error

Date: 2026-12-02. I edited only `tools/vissim/` (`build_scenario.py` and `README.md`) and committed nothing.
Car-following parameters are unchanged.

## 1. The factor, confirmed

I compared the `.inpx` link polyline length (Σ|Δxy| of the `linkPolyPoint`s) with the SUMO lane length of the
same edge:

| link | `.inpx` polyline | old SUMO net | ratio | new SUMO net | ratio |
|---|---:|---:|---:|---:|---:|
| 13 | 103.50 | 31.55 m | 3.2804 | 103.50 m | 1.0000 |
| 1 | 103.50 | 31.55 m | 3.2804 | 103.50 m | 1.0000 |
| 14 | 129.66 | 35.02 m | 3.70 | 129.66 m | 1.0000 |
| 11 | 133.04 | 36.13 m | 3.68 | 131.82 m | 1.009 |
| all 23 edges, median | | | 3.68 | | 1.0001 |

On links that netconvert does not trim at a junction, the ratio is exactly 1/0.3048 = 3.2808. Links that are
trimmed come out higher. The old net's junctions span 93 × 88 m; VISSIM's span 305 × 291 m (the `CoordFront`
x/y values), and the new net's span 305.1 × 290.5 m.

**Cause: the importer converts feet to metres on values that are already metres.** It is not a scaling bug and
not a wrong length field. The file declares `unitLenShort="FEET"`, but in an `.inpx` that is only VISSIM's display
unit; the geometry is stored in metres. Proof: link 13's polyline of 103.50 units is 339.6 ft only if the units
are metres, and VISSIM reports a max `pos` of 336.3 ft. `ni_importer_vissim.rs:671-680` reads `unitLenShort`
and multiplies every link point and connector position by `vissim_unit_to_meters("FEET")` = 0.3048
(lines 2832, 2869, 3029-3030). The C++ `NIImporter_Vissim.cpp` has no `unitLen` handling at all, so this
conversion was added on the Rust side and is not a faithful port.

## 2. Fix (tools/vissim only)

The brief allows edits only under `tools/vissim/`, so the importer itself is unchanged.
`build_scenario.py --netconvert <exe>` now handles the import:

1. It writes `project1_sumo/Project1_metres.inpx`, a byte copy of `Project1.inpx` with `unitLenShort="METERS"`.
   That makes the importer factor 1.0.
2. It runs `netconvert --vissim-file <copy> --ignore-errors --vissim.default-speed 58` into `Project1.net.xml`.
3. It generates routes, flows and PT buses, then applies `Project1_passive.nod.xml` (node 1 unregulated).

This patch is marked with a `shortcut:` comment. The real fix is to delete the `length_factor` scaling in
`ni_importer_vissim.rs`, which would match the C++, together with its unit tests at lines 3948-3978. The PT
stop workaround is also gone: it timed bus stops at VISSIM scale and dropped stops on the shrunken net. Stops now
use the `.inpx` positions in metres, clipped to the lane. The README now documents the one-command import.

I re-ran the import myself. `Project1.net.xml` is byte-identical apart from the generation timestamp, and
`Project1.rou.xml` and `Project1.sumocfg` are byte-identical.

## 3. Trajectory comparison re-run

Setup matches `trajectory_comparison.md`: the same frozen `traj_cmp/sumo.exe`, the same `run.rou.xml` (cars only,
`end=330`), `-b 0 -e 330 --step-length 0.1 --seed 1..3 --collision.action warn`, and the same `compare.py`
(only its output folder changed). Results are in `%TEMP%\opencode\traj_cmp_len\out_tol{2,5,10}.txt`.

| 5 s tolerance, all pairs | before (0.3048× net) | after (true-scale net) |
|---|---:|---:|
| link length SUMO / VISSIM max `pos`, median (min–max) | 0.27 (0.12–0.32) | **1.01 (0.84–1.19)** |
| matched pairs | 224 | 224 |
| position RMSE [ft], mean / median | 118.5 / 67.8 | **125.1 / 106.9** |
| speed RMSE [mph], mean / median | 12.9 / 11.2 | **10.2 / 8.7** |
| speed bias VISSIM − SUMO [mph] | +8.0 | −7.1 |
| time to end, SUMO − VISSIM [s], mean / median | −23.0 / −19.4 | −11.5 / −6.1 |
| population travel time VISSIM / SUMO [s] | 34.8 / 11.7 | 34.8 / 22.8 |
| veh-s in network, t ≥ 30.1 (s1) VISSIM / SUMO | 4676 / 1386 | 4676 / 2806 |
| share of samples < 0.5 mph, VISSIM / SUMO | 0.131 / 0.116 | 0.131 / 0.000 |
| collisions per seed (warn) | 0 / 0 / 0 | 0 / 5 / 3 |

The 2 s and 10 s tolerances give the same picture (position RMSE 122.0 / 124.3 ft, speed RMSE 9.9 / 10.3 mph).

**Why the old position RMSE looked better:** distance since entry is capped by trip length. On the 0.3048× net
SUMO vehicles left after about 11 s, so each pair's RMSE was taken over a short overlap window. The time-to-end
gap halved, and travel time and vehicle-seconds roughly doubled to about 60–65 % of VISSIM. The geometry error is
fixed.

**Geometry alone** (`traj_cmp_len/geom_only/`): the same true-scale net, but node 1 keeps netconvert's default
`priority` type, as the old net did. This gridlocks node 1: 50 % of samples below 0.5 mph, 2 teleports in
seeds 1 and 3, only 188 of about 340 trips finish, and position RMSE is 336 ft. On the true-scale net the
unregulated PASSIVE node is therefore required, not optional.

## 4. What is left (not tuned here)

- **SUMO never stops; VISSIM queues.** VISSIM's stopped share is 0.19–0.45 on links 7, 11 and 16 and 0.26 on
  connectors, and its mean speed on those links is 11.8–20.2 mph. SUMO runs 33–35 mph everywhere. SUMO is now
  about 7 mph *faster* (the old +8 mph bias was an artefact of queues on the 9–23 ft stubs). The cause is
  probably VISSIM's conflict-area or reduced-speed behaviour, not car-following.
- **Collisions at node 1.** There are 8 collisions in seeds 2 and 3 on the lanes leaving unregulated node 1
  (11_0 ×5, 14_0, 4_0, 7_0). Nobody yields at node 1, and on the longer approaches vehicles arrive together at full
  speed. VISSIM PASSIVE conflict areas allow the same overlap, but SUMO counts it as a collision.
- **Arrival process.** Entry headway sd is 0.88 s in SUMO vs 8.32 s in VISSIM; SUMO's arrivals are regular,
  not Poisson. This is unchanged and still caps the matching rate at about 64 %.
- **Importer.** The `length_factor` scaling should be removed in `ni_importer_vissim.rs` (outside this brief).
  The `.inpx` patch in `build_scenario.py` can then go.

## 5. Importer fixed (follow-up, 2026-12-02)

The `unitLenShort` → `length_factor` scaling (added in `27ac7607c`, absent from C++ `NIImporter_Vissim.cpp`) is
removed from `ni_importer_vissim.rs`; `from_pos`/`to_pos` are again pushed as raw strings, as in C++. The `.inpx`
patch in `build_scenario.py` is gone. Plain `netconvert --vissim-file Project1.inpx` now gives 13/1/14/11 =
103.50/103.50/129.66/131.82 m, and `build_scenario.py --netconvert` regenerates a net and routes byte-identical
(headers aside) to the patched-copy output used in §3, so the numbers above and in `project1_calibration4.md` /
`headway_comparison.md` stand. `cargo test -p sumo_core --lib -- vissim`: 18 passed.
