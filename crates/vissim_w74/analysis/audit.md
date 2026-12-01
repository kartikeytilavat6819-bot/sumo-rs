# VISSIM W74 audit

| file | function | finding | severity | evidence |
|---|---|---|---|---|
| `src/lib.rs` | `CarFollowingModel::from_vissim_id` (Create dispatch) | Omits the `IsPlatooningActive` branch that wraps the created model in `CPlatoonApproacherEnabledInteractionModel`. | low | 0x18003faa0 |
| `src/acceleration_builder.rs` | `build_acceleration` | In the `route_coord == 0.0` branch `field0` is made dependent on `recovery_flag`; the decompiled zero branch never calls `FUN_1801d8fe0` and never assigns `*param_2`, so `field0` is 0.0. Test `zero_route_coord_selects_the_zero_record` expecting 0.2 is unsupported. | medium | 0x1800442a0 |
| `src/platoon.rs` | `compute_acceleration_of_last_vehicle_towards_desired_gap` | `gap_count` is computed as `(records.len()*40 >> 3) as f64 * 0.8 - 1.0` (= 4N-1). The decompiled signed 64-bit expression `(byte_diff>>3) * -0x3333333333333333 - 1` evaluates to N-1. The accompanying comment's "0.8" formula is not supported. | high | 0x180386360 |
| `src/platoon.rs` | `compute_acceleration_of_last_vehicle_towards_desired_gap` | Test `last_vehicle_commits_to_the_recovered_hard_brake` expects -9.0, which only follows from the incorrect 4N-1 count; with the decompiled N-1 count the hard-brake branch does not trigger and the function returns 0.0. | medium | 0x180386360 |

## Resolution

- Factory platooning branch: **fixed** by `CreatedModel` and `from_vissim_id_with_platooning`.
- Acceleration-builder zero branch: **fixed**; `field0` is 0.0 and the test was corrected.
- Platoon `gap_count`: **contested, not changed**. Ghidra shows the magic
  constant `0xCCCCCCCCCCCCCCCD`, which is the 64-bit encoding used for
  multiplication by 4/5 after the byte shift. That yields 4N, then -1 -> 4N-1,
  matching the cleaned reconstruction and its self-check. The audit's N-1
  reading drops the implicit high-half/shift and is not supported.
- Platoon hard-brake test: **kept** for the same reason.
