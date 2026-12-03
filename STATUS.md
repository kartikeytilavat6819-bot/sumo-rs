# VISSIM port: status

Rewritten 2026-12-02 against HEAD `1dec4e18b`. Scope is `crates/vissim_w74`, its SUMO hook in
`mscf_model_wiedemann.rs`, `tools/vissim`, the bridge engine routes and the web engine panel. Every claim below
points at a report in `crates/vissim_w74/analysis/` (or `docs/`) and a number from it.
Rule for this file: an item counts as **proven** only if it has been compared with a VISSIM 2025 trace. Agreement
with the decompile, with hand-worked values, or with another run of our own code is **tested**, not proven.

The VISSIM oracle now exists (`vissim_reference_runs.md`): six PTV Vissim 2025 COM runs of Project1 (300 s after a
30 s warmup, seeds 1–3, signals off and on, 0.1 s per-vehicle trajectories, stable ID `(seed, veh_no, entry_time)`),
plus SG state and detector logs for the signals-on seeds. Nosig seed 1 re-runs byte-identically. Its note
"x/y = `CoordFront` in ft" is wrong: x/y are metres (`trajectory_comparison.md`, |Δxy|/Δpos median 0.30483).

## 1. What works and is tested

### 1a. Proven against VISSIM

- **VAP runtime (Project1, `vap_runtime.rs`).** `vap_vs_rbc_verdict.md`: given the recorded VISSIM detector input
  (open loop, 3 seeds × 3300 ticks), all 8 SGs equal VISSIM in **98.5 / 99.1 / 97.6 %** of seconds. Every VISSIM
  event (92 / 90 / 94) has a counterpart in the same order, at most **0.2 s** early. Commit `2dbd1f60e` then moved
  the first min-green end to 8.1 s, as in VISSIM; the verdict numbers are from before that commit and were not re-run.
- **The VISSIM link-7 slowdown is a dwelling bus, not yielding** (`link7_yielding.md`). On the oracle, link 7 averages
  30.40 mph before the PT-line-2 bus stops at t = 44 s and 0.68 mph after. All 63 conflict areas are `PASSIVE`, and
  there are no priority rules or stop signs. After adding the PT buses and making node 1 `unregulated`, link 7 MAE
  went **19.65 → 6.74 mph** and mean link MAE **8.73 ± 1.10 → 7.25 ± 1.02 mph** (10 seeds). Links 6 and 16 improved
  as well (12.10 → 5.29 and 21.63 → 7.66).
- **Links 12/21/22 carry traffic** (`project1_structural_fix.md`). Routes now continue past the VISSIM destination
  link, and mean link MAE fell 9.50 → 8.73 mph. After the bus change, 12 is at 5.82 and 21 at 4.69 mph MAE, but 22 has
  no overlap any more (`link7_yielding.md` §4, see section 3).
- **Free-flow speed.** On free links, SUMO speed is within about 3 mph of VISSIM (link 13: 32.3 vs 31.8 mph,
  `trajectory_comparison.md`).

All the speed numbers above were measured on the mis-scaled SUMO net (section 3, first item), so they will move when
the import is fixed.

### 1b. Tested against the decompile or against ourselves (not VISSIM)

`cargo test -p vissim_w74`, last full run 2026-12-01: **286 passed, 0 failed**: 224 lib, 14 `vissim-engine` bin,
16 `engine_regression`, 12 `vap_integration`, 11 `rbc_integration`, 5 `signalized_project1`, 4 `engine_determinism`.
`2dbd1f60e` changed `vap_integration.rs` and `signalized_project1.rs`; the suite was not re-run for this refresh.
Python: `tools/sumo_bridge/tests` 98 passed, 1 skipped (the end-to-end test needs `SUMO_BIN`/`NETCONVERT_BIN`).
`run_signalized.py --self-test` 27/27. `cargo test -p sumo_core --lib -- mscf_model_wiedemann mslcm_lc2013`: 16 passed.

These tests show:
- The translated W74 functions (README table: safety distance, slots 6/7/10–14, gap and state fillers, platoon
  helpers) return the values worked out by hand from the decompile. **Platoon `gap_count` is N-1** per the
  decompile, and `platoon.rs` is fixed (`platoon_gap_count.md`).
- The engine is deterministic. The engine binary (`927929358`) and the web engine panel (`cc7ff42f7`) are committed
  and wired. The bridge routes `/vap`, `/rbc` and `/pedestrians` follow `docs/engine-api.md` (with stubs).
- In SUMO, `w74ax`/`w74bxAdd`/`w74bxMult` reach `get_secure_gap` (53 → 56/57/63 m in unit tests). On the dense
  scenario they change results: going from `w74ax` 1 to 4 cuts lane changes 1042 → 322 and arrivals 720 → 187
  (`lanechange_wiring_effect.md`, `w74_dense_sweep.md`).
- Secure-gap mode had 0 collisions over 1170 Project1 runs (calibration 3). FullModel default collisions went from
  2/10 to 0/10 seeds after the stopping-distance cap (`fullmodel_collision_fix.md`). The 81 vType variants were not re-run.

## 2. Implemented but unproven against VISSIM

The source still has about 189 `UNPROVEN`/`ASSUMPTION`/"not decompiled" markers and 18 `shortcut:` notes (count from
2026-12-01).
- **Lane change** (`lane_change.rs`, `lane_change_gap.rs`): the `WunschSpwRichtung` tail and the Winner ALC gap checks.
  The direction encoding is still marked UNPROVEN. In SUMO, the opt-in `vissimW74LaneChange` hook runs (3484 answers
  in 300 s) but **changes nothing**: the `lc.xml` files are byte-identical with it on and off, for 3 `w74ax` values and
  2 seeds (`lanechange_wiring_effect.md`). The reasons are the stubbed `reserve` (`FUN_180387760`) and `GapParams`.
  No VISSIM lane-change trace has been compared yet.
- **Conflict areas and priority rules** (`conflict_gap.rs`, `conflict_handlers.rs`, `priority_real.rs`): Project1
  cannot test them (63 PASSIVE areas, 0 priority rules, `link7_yielding.md` §2). The crossing classifier
  `FUN_18004db20` is unported, and `conflict_validation.rs` still assumes the marker thresholds are critical gaps.
- **W74 car following against VISSIM.** The trajectory comparison exists (position RMSE 118.5 ft, speed RMSE 12.9 mph,
  n = 224 pairs), but the net-scale bug swamps it (section 3). The W74 parameters being inert on Project1
  (`project1_calibration3.md`) may also be a consequence of the 30 m links.
- **VAP in closed loop** and the VAP shortcuts 4–5 in `signalized-comparison.md` §5: the verdict replayed detectors
  open loop, and the SUMO net has no TLS, so signals-on SUMO runs have not been compared.
- **Pedestrians** (`pedestrian*.rs`): only the parameter getters are from the decompile. `viswalk_compare.py` has only
  run against its own synthetic baseline.
- **RNG** (`rng.rs`): xoshiro256++, seeding and uniform/normal/neg-exp are now taken from the MathBase/Utilities 2025
  decompile (`analysis/rng_mathbase.md`). No VISSIM random stream has been reproduced: the per-vehicle seed vectors
  and draw schedule are not recovered.
- **The `vissimW74FullModel` state mapping** (`mscf_model_wiedemann.rs:436`, `shortcut:`) and the FullModel collision
  fix: both have been checked only against SUMO runs.
- **Slot 13 candidate path**: 75 % of the longitudinal calls in the dense perf harness take the `Unsupported` →
  fallback path (`engine_performance.md`), so the translated path seldom runs.

## 3. What is known NOT to match, with evidence

- **Project1 net scale: fixed after this text was written.** The importer applied `unitLenShort="FEET"` (×0.3048)
  to `.inpx` geometry that is already metres; C++ has no such conversion. It is removed from `ni_importer_vissim.rs`
  and the net now matches VISSIM link lengths (`network_length_fix.md` §5). Speed numbers in 1a and below were
  measured on the 0.3048× net; `project1_calibration4.md` and `headway_comparison.md` are the true-scale re-runs.
- **The Rust RBC runtime does not match VISSIM** (`vap_vs_rbc_verdict.md`). All 8 SGs agree in **20.6 / 3.0 / 23.6 %**
  of seconds, it diverges at t = 0.1 s (SG4/8 green first, where VISSIM has SG2/6), and 13–17 events per seed have no
  counterpart. It stays a generic NEMA stand-in, and VAP is the Project1 reference engine.
- **Arrival process** (`trajectory_comparison.md`). SUMO entry headways are almost regular (sd **0.88 s**, mean 9.61),
  while VISSIM's are Poisson-like (sd **8.32 s**, mean 8.94). This caps the trajectory matching at 63.5 % (5 s
  tolerance). SUMO also inserts the full rate where VISSIM admits less (link 5: 33 vs about 39 in seed 1).
- **No vehicle-type mix.** VISSIM runs types 100/190/200/300 at 84/6/5/4 %, while SUMO runs one `vissimCar` plus the
  PT buses (`trajectory_comparison.md`).
- **Project1 link speeds after all fixes**: mean link MAE 7.25 ± 1.02 mph. Links 17 (12.36) and 18 (12.33) got worse
  because the bus queue starts about 20 s early on the short net. Links 15 and 22 have no overlap in any seed.
  There are 5 collision warnings in 10 seeds (merges at the unregulated node 1). In the oracle no same-lane pair is
  closer than 13 ft (`link7_yielding.md` §4).

## 4. What is missing entirely

- **Every 1a/3 comparison re-run on the true-scale net** (calibration 4 and the headway comparison have been).
- **Viswalk comparison.** No Viswalk export exists, only synthetic CSVs.
- **SUMO wiring for conflicts and priority.** `WiedemannNetwork` (`mscf_model_wiedemann.rs`) sends no priority or
  conflict input. Nothing in SUMO calls `sumo_signal_adapter.rs` (only `lib.rs` references it), and the SUMO net has
  no TLS for a signals-on run.
- **The W74 lane-change pieces that would make the hook differ from LC2013**: the real `reserve` (`FUN_180387760`),
  the real `GapParams`, the front and rear-reach checks, and cooperative informing.
- **Untranslated W74 vtable slots**: 0, 4 and 5 (lifecycle), plus the network/vehicle callback contract of slot 13.
- **A VAP verdict re-run after `2dbd1f60e`.** The signals-on SG/detector logs exist for 3 seeds, but no closed-loop test.

## 5. Next three things that would most improve fidelity (2026-12-02)

1. ~~Fix the VISSIM import scale~~ (done, `network_length_fix.md` §5). Re-run the link-MAE harness and
   `trajectory_comparison` on the true-scale net, and fix the node-1 collisions it exposes (0/5/3 per seed).
2. **Make SUMO demand look like VISSIM's**: Poisson arrivals (for example `flow` with `probability`, or a generated
   exponential schedule) and the 84/6/5/4 % type mix. Entry-headway sd 0.88 vs 8.32 s is the second-largest
   difference, and it limits per-vehicle matching.
3. **Then compare car following and lane change per vehicle** on the scaled net: headway and gap distributions and
   lane-change counts from the nosig trajectories against SUMO with W74 secure-gap and FullModel. In parallel, port
   `reserve`/`GapParams` so the lane-change hook can differ from LC2013 at all. Signals-on SUMO runs (TLS from the
   VAP engine) come after this.
