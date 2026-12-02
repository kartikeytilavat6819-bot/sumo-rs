# VISSIM port: status

Checked 2026-12-01 against HEAD `322e85c0c` plus the uncommitted files in this worktree. Scope is
`crates/vissim_w74`, its SUMO hook in `mscf_model_wiedemann.rs`, `tools/vissim`, the bridge engine
routes and the web engine panel. Everything here comes from the code, the test runs and the reports in
`crates/vissim_w74/analysis/` and `docs/`.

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
- Not run today: `cargo test -p sumo_core vissim_w74` (the fourth step of `tools/ci/run_all.ps1`).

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
- **Platoon `gap_count`**: `audit.md` reads N-1 and the code uses 4N-1. This is unresolved.
- **The `vissimW74FullModel` state mapping** from SUMO to VISSIM's state array is approximate
  (`mscf_model_wiedemann.rs:436`, `shortcut:`).

## 3. What is known NOT to match, with evidence

- **The W74 parameters are inert on Project1.** `project1_calibration3.md`, Result 1: 36 combinations ×
  10 seeds, plus extreme values (`ax` 10, `bxMult` 15), give bit-identical results in both modes (secure
  9.50 mph MAE, FullModel 8.90). SUMO uses `get_secure_gap` only for lane changing and insertion, never in
  `follow_speed`. On this sparse, mostly single-lane network it never binds.
- **FullModel collides.** Calibration 3: 2 collisions in 2/10 seeds at default settings, and none of the 81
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

- **VISSIM oracle runs.** There is a single reference: `vissim_ref_60_nosig.csv` (60 s, signals off,
  17 vehicles, one seed). Its `No` column is not a stable vehicle ID. There is no signals-on run:
  1072 of about 1075 headless VAP runs stopped with `VAPTOVVP.Init_VAPtoVVP ... DdeConnect`, and the result
  databases hold only `SIMULATIONRUN`. There are no headway, gap, queue or trajectory references.
- **Viswalk comparison.** No Viswalk export exists. The only outputs on disk are synthetic
  (`%TEMP%\opencode\viswalk_compare\synthetic_viswalk_d*.csv`).
- **The engine binary is not in any commit.** `src/bin/vissim-engine.rs`, its `[[bin]]` entry in
  `Cargo.toml` and `tools/sumo_bridge/engine_bin.py` are uncommitted work in progress. There is no
  release build in the shared target dir.
- **UI wiring.** `web/src/components/EnginePanel.tsx` exists but nothing imports it, so the browser never
  shows it.
- **SUMO wiring beyond longitudinal.** `WiedemannNetwork` in `mscf_model_wiedemann.rs:152-186` sends no
  priority, conflict or lane-change input (its handlers are `unreachable!()` or return `None`). Lane changes,
  insertion, conflicts and signals in a SUMO run are still SUMO's. Nothing in SUMO calls `sumo_signal_adapter.rs`.
- **Untranslated W74 vtable slots**: 0, 4 and 5 (lifecycle), plus the network/vehicle callback contract of
  slot 13 (crate README).
- **No dense-scenario results.** `tools/vissim/build_dense_scenario.py` and `dense_validation.py` exist,
  but the repo holds no results showing `get_secure_gap` binding or the W74 parameters having an effect.

## 5. Next three things that would most improve fidelity

1. **Get usable VISSIM reference runs**: longer runs, several seeds, stable vehicle IDs and a working VAP
   (fix the DdeConnect failure). Without a reference, nothing above can move from "unproven" to "matches".
2. **Fix the structural Project1 errors**: link 7 yielding, link 15/16 queueing and routes for 12/21/22.
   They cause most of the remaining error, so car-following changes cannot show up until they are fixed.
3. **Send lane-change and conflict decisions from `vissim_w74` into SUMO, then test on a dense multi-lane
   scenario.** Until then the ported lane-change, conflict and W74 gap code has no effect on any
   simulation result.
