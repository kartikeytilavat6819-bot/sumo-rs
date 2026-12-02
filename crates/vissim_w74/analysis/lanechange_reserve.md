# The real W74 lane-change `reserve` and `GapParams`

Date: 2026-12-02. This follows up `lanechange_wiring_effect.md` and `lanechange_wiring_trace.md`, which traced
the identical hook-on/off runs to two shortcuts: `reserve = speed * 10` and stub `GapParams`.

Sources: `D:\ptv-re\bin\Simulation.dll` (VISSIM 2027, SHA-256 `e451254e…0a50`), its Ghidra decompile in
`D:\ptv-re\decomp\Simulation\functions\`, disassembly from `D:\ptv-re\scripts\disasm.py`, and Network.dll's decompile
in `D:\ptv-re\decomp\Network\functions\`.

## 1. `reserve` = `FUN_180387760(veh, param_2)`

Ghidra shows only one parameter. The disassembly shows that `edx` (`param_2`) is not touched before
`call 0x180387b90`, and that `r8` is loaded with the member ahead (`[rax-0x28]`). So the real call is
`FUN_180387b90(veh, param_2, front)`. That is a thunk to `FUN_180387bf0(veh, behaviour, param_2, front)`. It calls the
car-following model's vtable `+0x10` with `GetActiveSafetyDistFactorLaneChg` (Network 0x180098690: behaviour `+0xc8`,
or 1.0 for ACC) and `param_2 != 1`, and returns `sd - front[+0x40]`.

```
if veh[+0x14c] not in 2..=4                      -> 0      (platooning state)
find own 40-byte entry in *(veh+0x9b0) members;  none / first member -> 0
front = previous entry's vehicle; needs !+0x148, +0x20, !+0x149, +0x30, +0x38 != 0
excess = ((sd - front.len) + front.len) - entry[+8]
excess <= 0 (or NaN)                             -> 0
t = sqrt(2*excess / -veh[+0x190]);  r = veh[+0x190]*0.5*t*t + t*veh[+0xd8];  maxsd(r, 0)
```

`+0x14c` is proven to be the platooning state: `PlatoonCreationConditions::FrontVehiclesPlatooningStateAllowsJoining`
(0x180387290) and `ApproachingVehiclesPlatooningStateAllowsApproach` (0x1803872b0) read it. **The reserve is 0 for every
vehicle that is not a platoon follower.** It is not a speed-based look-ahead. Port: `lane_change::reserve`.

## 2. `GapParams` (read by Winner ALC 0x1801abd00)

0x1801abd00 reads them straight from `CDrivingBehavior`. The `CDrivingBehaviorBase::Set*` setters of Network.dll name
each offset. `CDrivingBehaviorBase` is at offset 0: `IsAutomaticLaneChangeActive` reads `+0x458`, which is what
`SetAutomaticLaneChange` writes. Values are from Project1.inpx, the same in all 8 behaviours:

| offset | attribute | value |
|---|---|---|
| `+0xc0` | `LookBackDistMax` | 150 m |
| `+0x400` / `+0x408` | `ALC_delta_v_limit` / `ALC_v_limit_max` | 30 / 160 km/h |
| `+0x3f0` / `+0x430` | `ALC_T_r` / `ALC_T_r_cancel` | 1.4 / 0.4 s |
| `+0x3f8` | `ALC_tau_ego_faster_direct` | 1.0 |
| `+0x320` | `ACC_StandstillSafetyDistance` | 5 m |
| `+0x3e8` / `+0x410` | `ALC_a_d_r_acc` / `ALC_a_ego_d_f_acc` | -3 / -4 m/s² |

Port: `GapParams::VISSIM_DEFAULT`. UNPROVEN: that the loader stores the .inpx values unconverted. The `/3.6` on the
km/h fields agrees with that.

**0x1801abd00 asserts behaviour `+0x30 == 4`.** `+0x30` is the car-following model kind (`ICarFollowingModel::Create`:
2 = W74, 4 = ACC). So a W74 vehicle never runs this gap check. The old hook passed `lc_model: 4` for W74 vehicles,
which was wrong.

## 3. SUMO hook changes (`MSCFModel_Wiedemann::vissim_lane_change_state`)

- `reserve: 0`, because SUMO has no VISSIM platoons.
- No Winner ALC gap check, and the `rear` argument is gone, also from the `MSLCM_LC2013` caller.
  `shortcut:` VISSIM's non-ALC gap check for W74 is not decompiled, so SUMO's `blocked` flags decide.
- The validation harness's `w74_gap_params` shortcut is replaced by `GapParams::VISSIM_DEFAULT`.

## 4. Re-run (same script, dense scenario, 900 s, debug build)

`lc.xml` is **byte-identical on vs off** for `w74ax` 1, 2 and 4, for both seeds. All metrics also match the earlier
report.

| seed | w74ax | changes (off = on) | per edge (off = on): WA / AW / EA / AE / :A_1 / :A_4 |
|---|---|---|---|
| 1 | 1.0 | 1042 | 309 / 236 / 348 / 141 / 4 / 4 |
| 1 | 2.0 | 989 | 293 / 220 / 335 / 131 / 2 / 8 |
| 1 | 4.0 | 322 | 82 / 97 / 102 / 40 / 0 / 1 |
| 2 | 1.0 | 1075 | 332 / 238 / 345 / 148 / 4 / 8 |
| 2 | 2.0 | 1050 | 329 / 252 / 302 / 159 / 3 / 5 |
| 2 | 4.0 | 251 | 81 / 57 / 71 / 42 / 0 / 0 |

This is now true by construction. With `reserve = 0` the wish condition is `pos > pos_limit`. The adapter maps
`pos_limit` to `LaneQ::length`, which is never below the position on the current lane. So W74 never wishes in SUMO,
and the hook always returns `None`. The real lever is `LaneInfo::pos_limit` (`+0x10` from the lane-info concretizer
`FUN_180211380`). It probably sits before the lane end by VISSIM's lane-change distance, but that is UNPROVEN.
Decode it next.

VISSIM nosig trajectories (`vissim_ref\nosig_seed{1,2,3}_traj.csv`) do carry `lane`. All 137 547 samples are on lane
1 (Project1 is single-lane), so VISSIM shows **0 lane changes** on every link. There is nothing to compare against the
dense scenario.

## Tests added

- `lane_change::reserve_platoon_follower`: excess 9, b = -2 gives t = 3. Speed 10 gives 21, speed 5 gives 6, speed 2
  gives 0, gap 25 gives 0, and decel 0 gives NaN, which becomes 0.
- `lane_change::reserve_zero_outside_platoon`: states 0/1/5/255, first member, not found, and each failing front check.
- `lane_change_gap::vissim_default_decel_check`: own 10 vs rear 15 m/s needs 17 m. Gaps 30 and 21.2 accept; 20 and 17
  reject. Changing (T_r_cancel) accepts at 20. The standstill 5 m case accepts at 6 and rejects at 5.5. Also the
  no-rear speed and the front time check (t = 2.5 s).
- `lane_change_validation::alc_threshold_values`: thresholds re-derived as 21.6, 17.6, 30 and 5.
- The `sumo_core` hook tests now use the reserve-0 threshold (no wish at 300 m, wish at 300.5 m).
