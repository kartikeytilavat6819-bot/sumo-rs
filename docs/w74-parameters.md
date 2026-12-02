# W74 car-following parameters

Status as of 2026-12-01 (`98b646979`, after `0ad4fdcce Fix W74 parameter dispatch and FullModel collision guard`).
Everything below comes from the code. Line numbers refer to
`crates/sumo_core/src/microsim/cfmodels/mscf_model_wiedemann.rs` unless another file is named.

The W74 path only exists inside SUMO's Wiedemann model (`carFollowModel="Wiedemann"`). All W74 keys are
generic vType `<param key=… value=…/>` entries, read once in `MSCFModel_Wiedemann::new` (lines 233–252).
Booleans go through `string_utils::to_bool`, so an invalid value panics. Doubles go through `Parameterised::get_double`,
so a non-numeric value warns and falls back to the default (`crates/utils/src/common/parameterised.rs:68`).

## The six W74 parameters

| Key | Meaning | Default | Unit | Read at | Where it acts | Proven active? |
|---|---|---|---|---|---|---|
| `vissimW74` | Master switch. When true, builds `vissim_w74::FollowingBehavior` and enables the other W74 paths | `false` | bool | 234–245 | `get_secure_gap` (546), `vissim_sumo_input` (432, returns `None` without it) | **Yes.** Switches `get_secure_gap` from the plain Wiedemann value (below 53.0 m) to 53.0 m at 10 m/s (test `plain_wiedemann_secure_gap_ignores_w74_params`), and Project1 runs differ from plain Wiedemann |
| `vissimW74Full` | Hybrid mode: the decompiled step, with a fallback to the W74 controller when the predicted net gap is < 2 m | `false` | bool | 246–248 | `follow_speed` (329–385) | Flag parsing is tested (`vissim_full_flag_is_opt_in`). Not part of calibration 3. Calibration 1 measured 9.89 mph MAE with it |
| `vissimW74FullModel` | Use `vissim_w74::full_model::decide` (via `sumo_adapters::decide_sumo_step`) for longitudinal acceleration, capped by `full_model::gap_guard` | `false` | bool | 249–251 | `follow_speed` (312–327), only when `pred` is non-null | **Yes.** It changes Project1 results (see below). Also needs `vissimW74`, otherwise it falls back to plain Wiedemann (test `vissim_full_model_falls_back_without_w74_params`) |
| `w74ax` | W74 standstill distance `ax` → `FollowingBehavior.ax` | `2.0` | m | 239 | (a) secure gap: `min = 2·v + (ax − 1) + length` (`crates/vissim_w74/src/lib.rs:178`). (b) FullModel: `vehicle_params.0` → `fill_six_double_state` (`state_fill.rs`) and `state[2]`. (c) `vissimW74Full` controller `ax` (363) | **Reaches the code, inert on Project1.** Dispatched secure gap 53 → 56 m for `ax` 2 → 5 (test `w74_params_change_dispatched_secure_gap`). Project1 results bit-identical in calibration 3 |
| `w74bxAdd` | Additive part of the W74 safety distance → `FollowingBehavior.const_term` | `2.0` | m (secure-gap form) | 241 | (a) secure gap: `comfort = √vfactor · (bxMult·v + bxAdd) · scale` (`lib.rs:186`). (b) FullModel: `vehicle_params.1` → `fill_six_double_state` and `state[2]`. (c) `vissimW74Full` controller `bx_add` (364) | **Reaches the code, inert on Project1.** 53 → 57 m for `bxAdd` 2 → 6 (same test) |
| `w74bxMult` | Multiplicative part of the W74 safety distance → `FollowingBehavior.speed_coef` | `3.0` | s in the secure-gap form (it multiplies v in m/s) | 240 | (a) secure gap, see above. (b) FullModel: only indirectly, through `state[2]` = secure gap and `value_callback`. (c) `vissimW74Full` controller `bx_mult` (365) | **Reaches the code, inert on Project1.** 53 → 63 m for `bxMult` 3 → 4 (same test) |

Notes on the formulas:

- The secure-gap form (`approximate_gross_safety_distance`, from the decompiled DLL) is **linear** in speed:
  `max = (2·v + ax − 1)⁺ + L + (bxMult·v + bxAdd)⁺` with `vfactor = 1.0` and `scale = 1.0` hard-coded in
  `vissim_secure_gap` (566–579). SUMO then uses `max − L`. With the defaults, a 5 m car and v = 10 m/s give 53.0 m.
- The `vissimW74Full` controller uses the VISSIM manual form `d = ax + (bxAdd + bxMult·z)·√v`
  (`crates/vissim_w74/src/desired_distance.rs`), which is **square-root** in speed. So the two paths scale the same
  three parameters differently.
- With `vissimW74=true` alone ("secure-gap mode"), `get_secure_gap` returns
  `max(vissim_secure_gap, plain Wiedemann secure gap)` (546–563). `follow_speed` still uses SUMO's Wiedemann `_v`,
  so the W74 values only act where SUMO calls `get_secure_gap`, which is lane changing and insertion, never
  `follow_speed` (calibration 3, Result 1).

## SUMO vType inputs that the W74 path also reads

These are not W74 keys, but the W74 code consumes them:

| Input | Used for | Read at |
|---|---|---|
| `length` | `L` in the secure gap, and `state[0] = gap2pred + length` | 438–446, 566–579 |
| `accel` | `SumoVehicle.accel` (FullModel), and `max_accel` in the `vissimW74Full` controller | 454, 367 |
| `emergencyDecel` | `SumoVehicle.decel` and `emergency_decel` (W74 minimum acceleration), `gap_guard` floor, and `max_decel` in the controller | 452–454, 368 |
| max speed (`maxSpeed` × `speedFactor`, via `veh.get_max_speed()`) | `speed_limit` in the step input and the controller's desired speed | 312–323, 473 |
| `security` (Wiedemann `cc`, default 0.5) | the plain-Wiedemann term that the W74 secure gap is `max`-ed with, and the `_v` fallback | 221, 548–552 |
| `estimation` (default 0.5) | only the `_v` fallback | 222 |

## Fixed values (hard-coded, not configurable)

| Value | Where | Effect |
|---|---|---|
| `vfactor = 1.0`, `scale = 1.0` | `vissim_secure_gap` (572–577) | no speed-factor or scale on the comfort term |
| `z = 0.5`, `min_gap = 0.5` m | `vissimW74Full` controller (366, 369) | no per-driver W74 `z` sampling |
| predicted net gap < 2.0 m | `vissimW74Full` (357) | switches the hybrid mode to the controller |
| `behavior_flag = true`, `zs = 1.0`, `callback_context = 0`, `direction_flag = 0`, `recovery_flag = false` | `vissim_sumo_input` (463–471) | `true` makes `fill_six_double_state` read `(ax, bxAdd)` instead of `(0.5, 0.5)` |
| `state[4] = 0.0` | `vissim_sumo_input` (443) | `fill_six_double_state` outputs 0 and 4 are always 0, so `ax`/`bxAdd` only reach outputs 1, 2, 3 and 5 |

`vissim_w74::mapping::SumoW74Params` (`use_vehicle_z`, `standstill_fix`, `veh_class_ax`) is not read from any vType
and is not used outside `mapping.rs`. It is a library-only mapping and does not count as a live parameter.

## Parameters that measurably changed Project1 results

Source: `crates/vissim_w74/analysis/project1_calibration3.md` (`flow` demand, 10 seeds, mean ± sd over the seeds,
VISSIM network mean 23.93 mph). "secure" = `vissimW74=true`. "FM" = `vissimW74=true vissimW74FullModel=true`.

| Parameter (change) | Model | Mean link MAE (mph) | Network mean (mph) | Collisions (runs) | Emergency brakes | Changed? |
|---|---|---:|---:|---:|---:|---|
| baseline | secure | 9.50 ± 1.17 | 22.16 | 0 (0/10) | 4 | – |
| `vissimW74FullModel=true` | FM | 8.90 ± 0.98 | 22.04 | 2 (2/10) | 17 | **yes** |
| `security=0 accel=3.5` | secure | 8.91 ± 1.03 | 24.10 | 0 (0/10) | 0 | **yes** (best config) |
| `security=1 accel=3.5` | secure | 9.06 ± 1.00 | 22.53 | 0 (0/10) | 4 | **yes** |
| `accel=3.5` | secure | 9.24 ± 1.09 | 23.19 | 0 (0/10) | 4 | **yes** |
| `speedFactor=0.9` | secure | 10.66 ± 2.08 | 19.59 | 0 (0/10) | 4 | **yes** (worse) |
| `security=1 accel=3.5` | FM | 8.56 ± 0.99 | 22.93 | 1 (1/10) | 12 | **yes** |
| `security=0 accel=3.5` | FM | 8.57 ± 1.00 | 24.17 | 1 (1/10) | 3 | **yes** |
| `security=1` | FM | 9.11 ± 1.10 | 21.69 | 11 (3/10) | 35 | **yes** (more collisions) |
| `speedFactor=1.0` | both | same as default | | | | no |
| `estimation` {0, 1} at `accel=3.5` | both | no effect | | | | no |
| `w74ax` {1.5–2.5, 0.5, 10}, `w74bxAdd` {1.5–3, 0.5, 10}, `w74bxMult` {2–4, 0.5, 15} | both | bit-identical (secure 9.50, FM 8.90) | | | | **no** |

All the differences between configs are within about one seed sd (≈ 1.0 mph). Calibration 2 measured FM changes of
≤ 0.03 mph from the W74 trio; calibration 3, on the rebuilt binary, measured none.

## Still unproven

- **`w74ax`, `w74bxAdd`, `w74bxMult`**: unit tests prove they reach `get_secure_gap` through the vtable, but no
  simulation result has changed because of them yet. To prove them, run them on a multi-lane or dense scenario where
  `get_secure_gap` binds (lane change or insertion), or where FullModel slot 13 takes code 3 or 4.
- **`vissimW74Full`**: not swept since calibration 1, and its controller fallback (< 2 m gap) has no measured effect.
