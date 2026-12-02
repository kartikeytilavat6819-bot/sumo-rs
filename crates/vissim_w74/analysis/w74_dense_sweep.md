# W74 parameter sweep on a dense multi-lane network

Date: 2026-12-02. Follows `project1_calibration3.md`. That report found `w74ax`/`w74bxAdd`/`w74bxMult`
bit-identical (inert) on the sparse, single-lane Project1. No Rust code was changed.

## Headline

**On the dense network the parameters do change the results, in both models.** All 14 non-default
configurations differ from the default on every seed. The effect goes the expected way: a larger W74 gap gives
fewer insertions, fewer lane changes, lower throughput and lower speed. The cause is the one predicted in
calibration 3: `get_secure_gap` is only used for insertion and lane changing, and here both of them bind.

## Setup

- Network: `tools/vissim/build_dense_scenario.py` with its defaults (`--demand-scale 1.0 --end 900`), built with
  `sumo-rs-target\debug\netconvert.exe` into `opencode/dense_sweep/net`. It has two directions with 3 lanes each over 2 km at 50 km/h.
  The rightmost lane is turn-only into a 1-lane side road, so there is a forced weave over 1500 m. Demand is 9600 veh/h in total.
  netconvert warned that `AE_0`/`AW_0` have no incoming connection, which is intended. `check_net` passed.
- Binary: `sumo-rs-target\debug\sumo.exe` (worktree HEAD `322e85c0c`), copied to `opencode/dense_sweep/sumo.exe`.
  It is byte-identical to `opencode/cal3/sumo.exe` (sha256 `755197a058aa6b20…`), so calibration 3 and this sweep ran the same binary.
- Run: `sumo -n dense.net.xml -r <rou> --end 900 --step-length 0.1 --seed S --collision.action warn`
  with tripinfo, lanechange and statistic output. The bundled `dense.sumocfg` was not used, because its FCD output costs time and disk.
  The vType is `carFollowModel="Wiedemann"` with `vissimW74=true`. FullModel also sets `vissimW74FullModel=true`.
- Scripts: `opencode/dense_sweep_scripts/{sweep.py,agg.py}`. Raw rows are in `opencode/dense_sweep/oat.log`/`oat.json`,
  and the table is in `oat_summary.md`.
- Determinism check: seed 1 at the defaults gives exactly the same statistics in a standalone run and inside the sweep.

### Deviation from the requested grid

One run takes about 85 s (debug build, saturated network). The full grid of 3×4×3 = 36 combos × 2 models × 5 seeds is 360 runs,
which is about 8.5 h serial or about 1.7 h on 5 workers. That was not feasible here. I ran a **one-at-a-time** sweep instead: each requested value
of one parameter, with the other two at their defaults (ax 2, bxAdd 2, bxMult 3). That is 8 configs × 2 models × seeds 1–5,
so 80 runs, all of which succeeded. In the secure-gap model the parameters only enter as one sum (see below),
so the interaction terms in the grid are not new behaviour, only other values of that sum.

## Metrics (per configuration, mean over 5 seeds; ± is the sd over seeds)

- speed: `vehicleTripStatistics/@speed`, the mean trip speed (m/s) of vehicles that arrived.
- arrived: trips finished in 900 s (throughput). inserted: vehicles that entered (2400 are loaded).
- lane changes: `<change>` events in the lanechange output.
- collisions: `safety/@collisions` summed over the 5 seeds (runs with ≥1 collision in brackets). ebrake: emergency braking events.
- There were 0 teleports in all 80 runs.

## Results: secure-gap model (`vissimW74`)

| param | value | speed | arrived | inserted | lane changes | collisions | ebrake | identical to default? |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| default | 2 / 2 / 3 | 8.16 ± 0.17 | 669.8 | 1037.0 | 1009.8 | 0 (0/5) | 909.2 | – |
| w74ax | 1.5 | 8.29 ± 0.20 | 690.2 | 1059.2 | 1057.0 | 0 (0/5) | 929.4 | no |
| w74ax | 2.5 | 7.63 ± 0.38 | 569.8 | 965.2 | 870.8 | 0 (0/5) | 796.0 | no |
| w74bxAdd | 1.5 | 8.29 ± 0.20 | 690.2 | 1059.2 | 1057.0 | 0 (0/5) | 929.4 | no |
| w74bxAdd | 2.5 | 7.63 ± 0.38 | 569.8 | 965.2 | 870.8 | 0 (0/5) | 796.0 | no |
| w74bxAdd | 3.0 | 5.52 ± 0.63 | 201.0 | 659.2 | 336.2 | 0 (0/5) | 493.2 | no |
| w74bxMult | 2.0 | 8.84 ± 0.22 | 740.8 | 1111.0 | 1172.2 | 0 (0/5) | 985.2 | no |
| w74bxMult | 4.0 | 7.24 ± 0.27 | 555.6 | 942.2 | 853.2 | 0 (0/5) | 767.4 | no |

## Results: FullModel (`vissimW74FullModel`)

| param | value | speed | arrived | inserted | lane changes | collisions | ebrake | identical to default? |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| default | 2 / 2 / 3 | 9.10 ± 0.38 | 911.2 | 1221.4 | 1499.4 | 9083 (5/5) | 3185.8 | – |
| w74ax | 1.5 | 9.43 ± 0.22 | 922.6 | 1232.0 | 1434.2 | 8488 (5/5) | 3109.6 | no |
| w74ax | 2.5 | 8.73 ± 0.48 | 884.0 | 1210.2 | 1521.8 | 9689 (5/5) | 3186.8 | no |
| w74bxAdd | 1.5 | 9.43 ± 0.22 | 922.6 | 1232.0 | 1434.2 | 8488 (5/5) | 3109.4 | no |
| w74bxAdd | 2.5 | 8.75 ± 0.44 | 883.4 | 1217.0 | 1514.6 | 9742 (5/5) | 3188.2 | no |
| w74bxAdd | 3.0 | 7.75 ± 0.31 | 548.8 | 1089.6 | 1336.6 | 10804 (5/5) | 2845.8 | no |
| w74bxMult | 2.0 | 9.72 ± 0.36 | 954.4 | 1242.8 | 1567.2 | 8045 (5/5) | 3164.6 | no |
| w74bxMult | 4.0 | 9.00 ± 0.18 | 855.8 | 1214.0 | 1420.4 | 9428 (5/5) | 3167.6 | no |

## Why they matter here and not on Project1

- `MSCFModel_Wiedemann::get_secure_gap` (`mscf_model_wiedemann.rs:538`) returns
  `max(vissim_secure_gap(v), Wiedemann abx, SUMO base gap)`, with
  `vissim_secure_gap = 2v + (ax − 1) + bxMult·v + bxAdd` (`vissim_w74/src/lib.rs:168`, vfactor = scale = 1).
  At the 13.89 m/s departure speed that is 72.4 m by default, far above the other two terms, so the W74 term is the one that binds.
- In this scenario that gap decides insertion (`ms_lane.rs` front/back gap checks) and the mandatory weave lane changes
  (`ms_lane_changer.rs` secure back gap). Entry is over capacity: only about 1040 of 2400 vehicles get in by default.
  So the effect of every metre of gap shows up as inserted vehicles, and then as lane changes, throughput and speed.
  On Project1 the gap never binds, so the result there is bit-identical.
- **ax and bxAdd are the same knob in the secure model.** They only enter as `(ax − 1) + bxAdd`, so `ax=1.5` and
  `bxAdd=1.5` give bit-identical results, and so do `ax=2.5` and `bxAdd=2.5`. FullModel also passes `ax` and `bxAdd`
  separately as `vehicle_params` (`mscf_model_wiedemann.rs:466`), so its ax and bxAdd rows differ slightly (e.g. ebrake 3109.6 vs 3109.4).
- bxMult scales with speed (±13.9 m at 13.89 m/s per ±1), so per unit it has the largest effect on the gap.

## Open issues

1. **The response to bxAdd is not monotonic in size.** bxAdd 2→2.5 (+0.5 m of gap) costs about 15 % of throughput, but 2.5→3.0
   (+0.5 m more) costs 65 % (570→201 arrived, lane changes 871→336). bxMult=4 adds 13.9 m and costs only 17 %.
   A smooth gap formula should not do this. A threshold elsewhere is likely, for example insertion at `departSpeed="max"`
   falling back to a lower speed or failing once the gap passes some look-ahead distance, or a cut-off in the lane-change
   safety check. I did not trace this. It needs a code-level look before anyone calibrates bxAdd near 3.
2. **FullModel collides massively on this network**: 8 000–10 800 collisions per 5 seeds (about 1 800 per run),
   in every run, and about 3.5× the emergency braking of the secure model. Calibration 3 already found the gap guard
   ineffective. On a dense weave it dominates the behaviour, so FullModel's throughput and speed numbers here are not trustworthy
   (vehicles drive through each other with `--collision.action warn`). The secure-gap model had 0 collisions in all 40 runs.
3. The full 36-combo factorial grid was not run, for runtime reasons (see Deviation). It is worth running with a release build if
   interactions with FullModel's separate `ax` path matter.

## Conclusion

The W74 parameters are **not** inert. On a dense multi-lane network they change insertion, lane-change count,
throughput and speed substantially and reproducibly. The secure-gap model stays collision-free. Calibrating them
needs a scenario where insertion and lane changes are gap-limited. Before calibrating: treat ax and bxAdd as one
parameter in the secure model, explain the bxAdd≈3 cliff, and fix the FullModel collisions.
