# P2: speed-dependent max acceleration / deceleration (VISSIM MaxAccelerationFunction / MaxDecelerationFunction)

**Verdict: REVERTED (code not kept).** The speed function reduced nothing in the gate and made the stop-approach
brake distance worse (1.73 → 2.14). Accel bins did not improve (still 3/5). Pooled MAE and TTC are unchanged.

## Inputs
- Tables (`attr_defaults_values.md` §1–2, values PROVEN, field meaning LIKELY, km/h unit GUESS):
  MaxAccel `(0 km/h, 6.0), (160 km/h, 0)`; MaxDecel `(0 km/h, −9.0), (160 km/h, −1.0)` (nominal column only).
- Per-category tables are not recovered (`attr_defaults_values.md` dead ends 2–3), so one default table applies to all types.

## What was built (reverted, kept here for reference)
- `SpeedFunction(&'static [(f64, f64)])` in `crates/sumo_core/src/microsim/cfmodels/mscf_model_wiedemann.rs`:
  points in km/h, linear interpolation, clamped at both ends. `eval(speed_m_s)` converts m/s → km/h.
- Tables stored on `MSCFModel_Wiedemann` as `vissimMaxAccel` / `vissimMaxDecel: Option<SpeedFunction>`, set only
  when `vissimW74` is on. `None` keeps the scalars `myAccel` / `myEmergencyDecel`, so non-VISSIM models are unaffected.
- Helpers `max_accel_at(speed)` and `emergency_decel_at(speed)`, evaluated from the subject's current speed at:
  the controller (`max_accel`/`max_decel`), `vissim_sumo_input` (`accel`, `decel`, `emergency_decel`),
  `vissim_lane_change_state`, the native clamp in `v()`, `fullspeed` (`bmax`), and `emergency()`.
- Max decel maps to emergency decel as `-MaxDecel(v)` (9.0 m/s² at standstill, the SUMO default).
- The table is evaluated per call. Within one step the speed is the same, so the value is the same as one evaluation per step.
- `sumo_adapters.rs` needed no change: it reads the already-evaluated `SumoVehicle` fields.
- Two test pins changed to the evaluated values, and one new test (`speed_function_interpolates_and_clamps`) was added.

## Build and test
- `cargo test -p sumo_core --lib`: 161 passed, 2 ignored (with the change). New test passed.
- `cargo test -p vissim_w74`: 256 passed, 1 failed: `pedestrian_step::tests::potential_gradient_bends_around_a_wall`.
  That file has another agent's uncommitted edits (184 insertions). `vissim_w74` does not depend on `sumo_core`, so this
  failure is not caused by the speed function. It was not re-checked on a clean HEAD.

## Oracle before / after (`tools/vissim/*`)
Baseline = build at HEAD `00c61baf3`. "New" = the same build with the speed function on.

| Gate | Limit | Before | After (speed function) | Result |
|---|---|---|---|---|
| Pooled link MAE, `fidelity_scoreboard.py` (frozen binary, seeds 1-10) | ≤ 5.60 | 5.49 | 5.48 | pass, no gain |
| Accel p95 bins within 25 %, `accel_profile_oracle.py` | ≥ 4/5 | 3/5 (15-20 m/s, S/V p95 7.46) | 3/5 (15-20 m/s, 7.46, unchanged) | fail, no gain |
| TTC p5 SUMO/VISSIM, `ttc_distribution.py` | 0.5–2.0 | 0.51 (7.92 s) | 0.51 (7.94 s) | pass, no change |
| Stop-approach p50 brake distance S/V, `stop_approach_profile.py --rerun` | 0.75–1.25 | 1.73 (decel p50 S/V 0.11) | **2.14** (decel p50 S/V 0.17) | fail, **worse** |
| Collisions, 10 seeds | 0 | 0 | 0 | pass |

Why it does not move the accel bins: at 15–20 m/s the SUMO accel p95 is capped by Wiedemann following, not by
the max-accel limit (the same finding as `accel_fit_applied.md`). A speed-dependent max does not change that cap.
The stop-approach cause was not isolated. The likely candidate is the emergency decel falling from 9.0 to about 7.0 m/s² across the 0–40 km/h approach speeds (the table is −9 → −1 over 0–160 km/h), which weakens braking capacity. Separating that from the higher max accel would need a run with only the decel table on.

## Keep or revert
Revert. The gate says keep the code only if nothing regresses, and the one permitted exception (a clear accel-bin
improvement with MAE ≤ 5.60) did not happen. The stop-approach ratio regressed from 1.73 to 2.14. Code reverted with
`git checkout`. This document is the only output.

## Harness notes
- The MAE and TTC harnesses run `%TEMP%\opencode\cal6w\frozen\sumo.exe`, not the freshly built `sumo.exe`. For the
  "after" MAE run I temporarily copied the new build over the frozen binary and restored it afterwards (SHA-256 verified,
  `CA07EC39…`). Without that, the MAE number would have measured the frozen binary and told us nothing.
- The stop-approach run used `--sumo` with a copy of the new build. The default `sig_replay/sumo.exe` was untouched.
- The debug `sumo.exe` was locked by a running PID (a Project1 sim from `tools/sumo_bridge/server.py`). The old file was
  renamed to `sumo.exe.p2-old-running` and the build was re-run. No process was killed.

## Not checked
- Per-category tables (not in the decompile) and the km/h unit (GUESS) were not tested.
- Only the nominal column was used. The min/max columns were ignored.
- `myMinAccel = 0.2 * myAccel` (constructor-time) and `myMaxApproachingDecel` stay scalar.
- A version that applies the table only to `vissimW74FullModel` (not the native `v()` path) was not tried.
  Changing the gate scope is a follow-up, not part of this verdict.
