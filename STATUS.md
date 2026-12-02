# VISSIM port: status

Checked 2026-12-01 against HEAD `322e85c0c`; updated 2026-12-02 (after `16b246645`) with the reports listed in
section 0. Scope is
`crates/vissim_w74`, its SUMO hook in `mscf_model_wiedemann.rs`, `tools/vissim`, the bridge engine
routes and the web engine panel. Everything here comes from the code, the test runs and the reports in
`crates/vissim_w74/analysis/` and `docs/`.

## 0. Changes since 2026-12-01 (each has a report in `crates/vissim_w74/analysis/`)

- `platoon_gap_count.md`: `gap_count` is N-1 (decompile), `platoon.rs` fixed.
- `w74_dense_sweep.md`: on the dense multi-lane network the W74 parameters do change results (insertion and
  lane-change gaps bind), unlike Project1.
- `project1_structural_fix.md`: routes now continue past the VISSIM destination link to 12/21/22; mean link
  MAE 9.50 → 8.73 mph. Link 7 (19.7 mph) and links 15/16 are unchanged; links 2/3 need a different net import.
- `fullmodel_collision_fix.md`: FullModel speed is capped by SUMO's stopping-distance-safe speed; default
  collisions 2/10 seeds → 0/10. The 81 vType variants were not re-run.
- `sumo_lanechange_wiring.md`: opt-in `vissimW74LaneChange` makes W74 answer `MSLCM_LC2013::wantsChange`.
  It runs, but on the dense scenario it changes no lane change (same direction as LC2013, SUMO's gap is stricter).
- `vissim_reference_runs.md`: six real VISSIM 2025 runs (300 s, seeds 1–3, signals off and on) with stable
  vehicle IDs. The DdeConnect failure is VAP `debug="true"` (debugger hookup); with `debug="false"` VAP runs.
  One signal-state trace (seed 1).
- The engine binary and the web engine panel are committed and wired (`927929358`, `cc7ff42f7`).

Sections 2–4 below are the 2026-12-01 text; items struck by section 0 are marked *(resolved)*.

## 1. What works and is tested

`cargo test -p vissim_w74` (run today, private target dir): **286 passed, 0 failed**.

| Test target | Passed |
|---|---:|
| lib unit tests (`src/*.rs`) | 224 |
| `src/bin/vissim-engine.rs` (uncommitted, see section 4) | 14 |
| `tests/engine_regression.rs` | 16 |
| `tests/vap_integration.rs` | 12 |
| `tests/rbc_integration.rs` | 11 |
| `tests/signalized_project1.rs` | 5 |
| `tests/engine_determinism.rs` | 4 |

Python (run today):
- `python -m unittest discover -s tools/sumo_bridge/tests`: **98 passed, 1 skipped**. The skipped one is the
  end-to-end test, which needs `SUMO_BIN` and `NETCONVERT_BIN`. 8 of the 98 are `test_engine_routes.py`.
- `python tools/vissim/run_signalized.py --self-test`: **27/27** checks match the Rust unit-test values.
- 2026-12-02: `cargo test -p sumo_core --lib -- mscf_model_wiedemann mslcm_lc2013`: 16 passed.

The tests show the following, and nothing more:
- The translated W74 functions (README table: safety distance, slots 6/7/10–14, gap and state fillers,
  platoon helpers) return the values worked out by hand from the decompile.
- The engine is deterministic: equal inputs give bit-identical traces.
- The VAP parser/runtime, RBC runtime and signal engine run Project1's real `Proj1.VAP`, PUA and `.inpx`
  files without errors and give the cycle traced in `docs/signalized-comparison.md` (58.0 s on an empty network).
- In SUMO, `w74ax`/`w74bxAdd`/`w74bxMult` reach `get_secure_gap` (53 → 56/57/63 m in the unit tests).
- Over 1170 Project1 runs, secure-gap mode (`vissimW74=true`) had 0 collisions (calibration 3).
- The bridge routes `/vap`, `/rbc` and `/pedestrians` follow `docs/engine-api.md` (their tests use stubs).

## 2. Implemented but unproven against VISSIM

None of the following has been compared with VISSIM output. The source has 189 `UNPROVEN`/`ASSUMPTION`/
"not decompiled" markers and 18 `shortcut:` notes.
- **Lane change** (`lane_change.rs`, `lane_change_gap.rs`): `WunschSpwRichtung` tail and the Winner ALC gap
  checks. Even the direction encoding (1 = left) is marked UNPROVEN. `lane_change_validation.rs` checks
  properties the code should have (gap safety, mandatory change, determinism), not that it matches VISSIM.
- **Conflict areas and priority rules** (`conflict_gap.rs`, `conflict_handlers.rs`, `priority_real.rs`):
  `conflict_validation.rs` assumes the marker thresholds are critical gaps (marked ASSUMPTION).
- **VAP runtime**: no VISSIM signal trace exists. Timer accumulation, the initial state and the
  same-tick detector edge case are assumptions (`vap.rs:1281`, `vap_runtime.rs:560`).
- **RBC runtime**: the step logic is generic NEMA ring-barrier timing, not decompiled (`rbc_runtime.rs:10`).
  For the same intersection it gives a different cycle from VAP (71–73 s vs 56–106 s).
- **Pedestrians** (`pedestrian*.rs`): the social-force parameter getters are taken from the decompile, but
  the step and population code are not. `viswalk_compare.py` has only ever run against its own
  synthetic baseline.
- **RNG** (`rng.rs`): the analysis identifies xoshiro256++, but `MATHBASE.DLL` is not decompiled, and no
  VISSIM random stream has been reproduced.
- *(resolved)* **Platoon `gap_count`**: `audit.md` reads N-1 and the code uses 4N-1. This is unresolved.
- **The `vissimW74FullModel` state mapping** from SUMO to VISSIM's state array is approximate
  (`mscf_model_wiedemann.rs:436`, `shortcut:`).

## 3. What is known NOT to match, with evidence

- **The W74 parameters are inert on Project1.** `project1_calibration3.md`, Result 1: 36 combinations ×
  10 seeds, plus extreme values (`ax` 10, `bxMult` 15), give bit-identical results in both modes (secure
  9.50 mph MAE, FullModel 8.90). SUMO uses `get_secure_gap` only for lane changing and insertion, never in
  `follow_speed`. On this sparse, mostly single-lane network it never binds.
- *(resolved at default settings)* **FullModel collides.** Calibration 3: 2 collisions in 2/10 seeds at default settings, and none of the 81
  vType variants is collision-free (226/810 runs, 464 collisions). The `gap_guard` does not stop the
  two collisions on lane `19_0` (gaps −0.54 m and −0.46 m). The cause is not traced.
- **Project1 speeds are far off.** Even the best configuration has 8.91 ± 1.03 mph mean link MAE. Link 7 is
  about 21 mph off (VISSIM 10.7 mph, yielding), links 15/16 about 22–31 mph (queueing), and links 2, 3, 12,
  21 and 22 never overlap (routes missing). These errors are structural, not car-following. Every tuning gain
  is within one seed sd (about 1 mph).
- **Slot 13 is mostly not exercised.** In the dense perf harness, 75% of longitudinal calls took the
  `Unsupported` → fallback path (`engine_performance.md`), so the translated candidate path seldom runs.
- **The Rust VAP and RBC engines disagree** on Project1 (lagging vs leading lefts, cycling vs resting in
  green). At most one of them can match VISSIM (`signalized-comparison.md` §5).

## 4. What is missing entirely

- *(resolved: `vissim_reference_runs.md`)* **VISSIM oracle runs.** There is a single reference: `vissim_ref_60_nosig.csv` (60 s, signals off,
  17 vehicles, one seed). Its `No` column is not a stable vehicle ID. There is no signals-on run:
  1072 of about 1075 headless VAP runs stopped with `VAPTOVVP.Init_VAPtoVVP ... DdeConnect`, and the result
  databases hold only `SIMULATIONRUN`. There are no headway, gap, queue or trajectory references.
- **Viswalk comparison.** No Viswalk export exists. The only outputs on disk are synthetic
  (`%TEMP%\opencode\viswalk_compare\synthetic_viswalk_d*.csv`).
- *(resolved)* **The engine binary is not in any commit.** `src/bin/vissim-engine.rs`, its `[[bin]]` entry in
  `Cargo.toml` and `tools/sumo_bridge/engine_bin.py` are uncommitted work in progress. There is no
  release build in the shared target dir.
- *(resolved)* **UI wiring.** `web/src/components/EnginePanel.tsx` exists but nothing imports it, so the browser never
  shows it.
- *(lane change wired, no effect yet; conflict/priority still not sent)* **SUMO wiring beyond longitudinal.** `WiedemannNetwork` in `mscf_model_wiedemann.rs:152-186` sends no
  priority, conflict or lane-change input (its handlers are `unreachable!()` or return `None`). Lane changes,
  insertion, conflicts and signals in a SUMO run are still SUMO's. Nothing in SUMO calls `sumo_signal_adapter.rs`.
- **Untranslated W74 vtable slots**: 0, 4 and 5 (lifecycle), plus the network/vehicle callback contract of
  slot 13 (crate README).
- *(resolved: `w74_dense_sweep.md`)* **No dense-scenario results.** `tools/vissim/build_dense_scenario.py` and `dense_validation.py` exist,
  but the repo holds no results showing `get_secure_gap` binding or the W74 parameters having an effect.

## 5. Next three things that would most improve fidelity (2026-12-02)

1. **Compare against the new VISSIM references**: re-point `compare_scenario.py` to the nosig/sigon seed 1–3
   files with the `(veh_no, entry_time)` ID, and compare `vap_runtime.rs` green onsets with `sigon_seed1_sg.csv`.
   This is what finally moves items in section 2 from "unproven" to "matches" or "differs".
2. **Link 7 yielding and links 15/16 queueing on Project1**: still the largest errors (19.7 / 22–32 mph MAE).
   They need SUMO's junction/conflict behaviour to match VISSIM, i.e. send conflict and priority input from
   `vissim_w74` (the `shortcut:` handlers in `mscf_model_wiedemann.rs`) and replace the approximate FullModel
   state mapping, which is why W74 returns a = 0 when closing on a stopped car.
3. **Make the lane-change hook matter**: decode the W74 reserve (`FUN_180387760`) and the remaining `GapParams`,
   then re-run the dense scenario; today the hook gives LC2013's answer in every case.
