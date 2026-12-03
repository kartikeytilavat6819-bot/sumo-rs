# P2: why 94.7 % of slot-13 longitudinal calls take the fallback

Red test: `crates/vissim_w74/tests/slot13_fallback.rs::fallback_ratio_dense_mix` (`#[ignore]`d, asserts ratio < 0.40).
Scope: read-only on the repo and the decompile. This file is the only output.

## 1. Root cause (ranked, with evidence)

**Leading cause (high confidence): the port passes the vehicle's max speed (m/s) into the slot as
`speed_limit`, but the original reads `CDrivingBehavior + 0xa8`, which is a distance in metres in the
same units as `state[0]`.** Every follower with gap ≥ ~8.9 m then satisfies `speed_limit <= p0`
and takes code 0 (fallback), regardless of driving state.

Evidence, Rust side:
- `crates/sumo_core/src/microsim/cfmodels/mscf_model_wiedemann.rs:570` `speed_limit: max_speed`.
- `mscf_model_wiedemann.rs:536` `state[0] = gap2pred + self.myType.get_length()` (a distance, metres).
- `crates/vissim_w74/src/slot13.rs:75` `speed_limit = inputs.speed_limit` (doc at :31 says
  "`*(behavior+0xa8)`", so the port knows the source is +0xa8 but feeds it max speed).
- `crates/vissim_w74/src/slot13.rs:80` `if speed_limit <= p0 || p1 < s5 { 0 }`.
- `crates/vissim_w74/src/action.rs:47` (sibling slot 11) uses the same field as a distance: `if d < speed_limit`.
- The test header (`slot13_fallback.rs:3-5`) states "speed_limit = max speed", i.e. the port's assumption, not a decompile fact.

Evidence, decompile side (`D:\ptv-re\decomp\Simulation2025\functions\0x18002aaa0.c`, slot 13 of the build that runs; the 2027 address pairs 1:1 per `simulation_build_mismatch.md` §3):
- Line 47: `if (*(double *)(*(longlong *)(param_1 + 8) + 0xa8) <= dVar1)` → code 0. `dVar1 = *param_4` = state[0].
- `0x18002a2c0.c` (slot 1, state extract) writes `*param_2 = *(double*)(behavior + 0xa8)` when there is no leader (`param_3[1] == 0`), and `(leader.pos − own.pos) − param_3[9]` (a gap) when there is one. So `+0xa8` is the **free-road default of state[0]**, a distance in the gap's units. When no leader exists, `p0 == +0xa8`, so `speed_limit <= p0` holds and the slot correctly routes to the network path (code 0). That makes the decompile self-consistent, and it means the port's `max_speed` is the wrong quantity.
- The other constants in slot 13 are the same as the Rust (`-2.0` at `DAT_18046a070`, `2.0` at `DAT_180469e00`, etc.). No constant or units error was found in the state filler (`0x18002a8a0.c` vs `state_fill.rs`).

Hypotheses ruled out:
- **Branch translation (inverted comparison / wrong slot id / off-by-one):** `slot13.rs:77-103` matches `0x18002aaa0.c` line by line (outer `p5<p0 || p1<=-2`; `s0<p0`; `s4<p0`; `s2<=p1`; `s3<=p1`; the `s1` tie rule `p1<=s1 && s1!=p1`). Verified against the decompile. Not the cause.
- **Constant or unit error in p0/s5 (x/3.6, etc.):** the state filler and the `p0` mapping have no km/h conversion, and the decompile has no /3.6 in this path. Not the cause. (The port's p0 is a distance throughout.)
- **`p1` source:** `p1 = speed − predSpeed` (`mscf_model_wiedemann.rs:537`) matches slot 1's `dv`. Not the cause.

Reproduction: a standalone re-implementation of the test's classifier (inline `python -I -c`, no file written) gives **31848 / 1362 / 430 at speed_limit = 13.9**, matching the red test's numbers exactly, so the failure mode is reproduced.

## 2. Exact fix

- **Function:** `mscf_model_wiedemann.rs::vissim_sumo_input` (line 570), and the same field in the test fixture `slot13_fallback.rs` (`MAX_SPEED`).
- **Constant:** replace `speed_limit: max_speed` with the value of `CDrivingBehavior + 0xa8` (metres). **The value is not yet known.** No store to `+0xa8` was found in `Simulation2025/functions` (`grep "xa8)\s*=[^=]"` returned nothing). Its writer is probably a setter reached through a CDrivingBehavior accessor, but the accessor names are not in `index.tsv`. The candidates to check are the attribute bindings `StandstillDistance` (`180098a80.c`/`180098b50.c` wrap CDrivingBehavior double get/set) and `LookAheadDistMin/Max` (`180061fe0.c:3048/3073`). Confirm the offset first.
- **Test pin to update:** `mscf_model_wiedemann.rs:1271` asserts `(si.speed_limit, si.max_accel) == (13.9, m.myAccel)`. That assertion encodes the wrong semantics and must change with the fix.

## 3. Expected fallback ratio after the fix (estimated)

Using the same classifier and the test grid (33,640 calls), `p0 = gap + 5`, `s5 = s1 = s3 = d3`, `d3 = ((p0 − safe)/(0.5·safe + 40))²`:

| speed_limit (m) | fallback ratio | code 0 | code 3 | code 4 |
|---|---|---|---|---|
| 13.9 (current) | **0.947** | 31848 | 1362 | 430 |
| 30 | 0.874 | 29412 | 3798 | 430 |
| 50 | 0.785 | 26414 | 6796 | 430 |
| 100 | 0.629 | 21143 | 12067 | 430 |
| ≥ 250 | **0.619** | 20830 | 12380 | 430 |

**The red test will not pass from this fix alone.** The ratio floors at about 0.62 for any large +0xa8. The reason is the second code-0 term, `p1 < s5`: whenever the follower is not faster than its leader (`v ≤ vl`, about half the grid), the slot returns code 0, and that path (network/comfort-gap, `slot13.rs:129`) is not ported. The fallback therefore stays above 0.40 until either (a) the code-0 network/comfort-gap path is ported, or (b) the test's state mapping changes so `s5` is not a free-road term. Either is a separate task. Also check the test fixture (`slot13_fallback.rs:7-8` `MAX_SPEED`), which must change with the fix.

## 4. Max accel / decel in the port (scalars, not functions)

All sites use the scalar `myAccel` / `myEmergencyDecel`. Nothing reads `MaxAccelerationFunction` tables.
- `crates/sumo_core/src/microsim/cfmodels/mscf_model_wiedemann.rs:551` `accel: self.myAccel` (vehicle), `:549-550` `decel`/`emergency_decel = myEmergencyDecel`; `:717-718` the same pair in the second path.
- `crates/vissim_w74/src/sumo_adapters.rs:241-242` `emergency_decel: v.emergency_decel, max_accel: v.accel` (the one place the scalar enters the W74 step).
- `crates/vissim_w74/src/step.rs:36` `max_accel` in `StepInputs`, and `:67` `acceleration.clamp(-emergency_decel, max_accel)`.
- `mscf_model_wiedemann.rs:249-250` `myMinAccel = 0.2·myAccel`, `myMaxApproachingDecel`; `:909` `accel = max2(min2(accel, self.myAccel), -self.myEmergencyDecel)`; `:1019` `-self.myEmergencyDecel`.
- `crates/vissim_w74/src/controller.rs:13-14, 42, 48` (fallback controller, scalar `max_accel`/`max_decel`), fed at `mscf_model_wiedemann.rs:396-397`.

## 5. Integration point for the VISSIM `MaxAccelerationFunction` / `MaxDecelerationFunction` tables

The table is a speed function, so it must be evaluated at the subject's current speed before the step. The step only takes a scalar, so the integration is:
1. `mscf_model_wiedemann.rs:551` and `:718`: replace `self.myAccel` with `self.max_accel_at(speed)` (and the decel equivalent for `emergency_decel`/`decel` if the table covers it). `speed` is already in scope in `vissim_sumo_input` (line 512).
2. `sumo_adapters.rs:242` `max_accel: v.accel` takes the already-evaluated value, so no signature change is needed there.
3. `mscf_model_wiedemann.rs:909` and `:1019` take the same evaluated value. The table data comes from the agent extracting `NetworkAttrIF` (`attr_defaults.md`: the getter binds to `CANMDefaults::(VehicleCategory)`, returning `CMaxAccelerationFunction*`).

## 6. Not checked

- The 2027 slot-13 decompile (`0x1800433a0`) was not read. It is absent from `from_vm/Simulation`, which the brief lists as the 2025 corpus (I used `D:\ptv-re\decomp\Simulation2025`, the build the notes say runs, and it has `0x18002aaa0`).
- The value and writer of CDrivingBehavior `+0xa8` (see §2). This is the main open item; the fix's effect cannot be quantified until it is known.
- No cargo run, per the brief; the 0.947 reproduction is a standalone classifier, not the Rust binary.
