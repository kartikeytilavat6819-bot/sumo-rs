# VISSIM Wiedemann 74 translation

Readable Rust translations from VISSIM 2027 `Simulation.dll` decompilation.

## Translated

| Address | Symbol | Rust |
|---|---|---|
| `0x18003faa0` | `ICarFollowingModel::Create` | `CarFollowingModel::from_vissim_id` |
| `0x180042ef0` | `CWiedemann74InteractionModel::ApproximateGrossSafetyDistance` | `approximate_gross_safety_distance` |
| `0x180043780` | `CWiedemann74InteractionModel::GetW74axAddInternal` | `get_w74_ax_add_internal` |
| `0x180042d40` | W74 slot 1 state extraction | `state_extract::extract_state_1` |
| `0x180042e40` | W74 slot 2 state extraction | `state_extract::extract_state_2` |
| `0x18004aea0` | conflict-area gap dispatch | `conflict_gap::check_conflict_area_gap` |
| `0x18004d910` | crossing-state handler | `conflict_gap::handle_crossing` |
| bridge | real gap formulas → state extraction | `state_real::extract_state_real` |
| `0x1800437e0` | standstill/gap distance | `gap_real::standstill_gap_distance` |
| `0x18003fc60` | relative distance | `gap_real::relative_distance` |
| `0x180043990` | four-double gap filler | `gap_real::fill_four` |
| `0x180043190` | six-double W74 state filler | `state_fill::fill_six_double_state` |
| `0x1800433a0` | W74 slot 13 dispatcher (codes 3/4) | `slot13::slot13` |
| composition | one W74 acceleration step | `step::step` |
| controller | stable W74 desired-distance controller | `controller::acceleration` |
| `0x1800442a0` | W74 slot 14 acceleration/result builder | `acceleration_builder::build_acceleration` |
| `0x1800445b0` | acceleration-candidate builder | `acceleration_candidates::acceleration_candidates` |
| manual 1.20.11.7 | W74 desired distance `d = ax + (bx_add + bx_mult*z)*sqrt(v)` | `desired_distance::desired_distance` |
| `0x180042190` | W74 vtable slot 7 closing threshold | `closing_threshold::closing_threshold` |
| `0x180043d80` | W74 comfort-gap builder | `comfort_gap_real::build_comfort_gap` |
| `0x1800430a0` | W74 vtable slot 6 comfort-gap setup | `comfort_gap::slot6` |
| `0x180043cc0` | W74 vtable slot 12 unpacker | `comfort_gap::slot12` |
| `0x1800432e0` | W74 vtable slot 11 action-state selector | `action::action_state` |
| `0x180043c60` | W74 vtable slot 10 (name not recovered) | `thresholds::reaction_time_thresholds` |
| `0x180042260` | shared W74/W99 minimum-threshold helper | `thresholds::min_threshold` |
| `0x1800422b0` | shared W74/W99 distance formula | `thresholds::distance_formula` |
| `0x180385db0` | `ComputeAccelerationOfPlatoonFollowerVehicle` | `platoon::compute_acceleration_of_platoon_follower_vehicle` |
| `0x180386360` | `CMotionCalculatorForLastVehicleOfPlatoonPartImpl::ComputeAccelerationOfLastVehicleTowardsDesiredGap` | `platoon::compute_acceleration_of_last_vehicle_towards_desired_gap` |
| `0x180387760` | lane-change reserve of a platoon follower (`WunschSpwRichtung`), with the `0x180387b90`/`0x180387bf0` tail | `lane_change::reserve` |
| 2025 `0x1801453b0` / `0x1801c8d70` (2027 `0x180189990` / `0x180211380`), Op.dll 2025 `CLaneChangePositionDistribution`, `0x180042b20`, `0x180041fd0` | `LaneInfo::pos_limit`: `Concretize`, `AktSpurInfo` step, lane-change position, `LaneChangeDistanceScaleFactor`, non-connecting lane info | `lane_change::{concretize, refine_lane_info, non_connecting_lane_info}`, `sumo_adapters::sumo_pos_limit` |
| MathBase.dll `0x18001eed0` / `0x18001f190`, Utilities.dll `0x180042560`, `0x18002d340`/`0x18002ce00`/`0x18002d280` | `RNGs::xoshiro256plusplus` seeding, `CSimulationRNG::CreateFromRNG`, uniform/normal/neg-exp `Sample` | `rng::Xoshiro256pp` |
| Network.dll `CDrivingBehaviorBase::Set*` | behaviour offsets read by Winner ALC `0x1801abd00` (ALC/ACC attributes) | `lane_change_gap::GapParams::VISSIM_DEFAULT` |

## SUMO integration

The translated model is opt-in on SUMO's existing `Wiedemann` car-following
model. Normal SUMO behavior is unchanged unless `vissimW74` is set:

```xml
<vType id="car" carFollowModel="Wiedemann">
    <param key="vissimW74" value="true"/>
    <param key="w74ax" value="2.0"/>
    <param key="w74bxAdd" value="2.0"/>
    <param key="w74bxMult" value="3.0"/>
    <!-- optional experimental full acceleration step -->
    <!-- <param key="vissimW74Full" value="true"/> -->
</vType>
```

Verified mapping from VISSIM's XML loader:

| VISSIM | SUMO parameter | Internal role |
|---|---|---|
| `w74ax` | `w74ax` | standstill distance |
| `w74bxAdd` | `w74bxAdd` | constant term |
| `w74bxMult` | `w74bxMult` | speed coefficient |

## Current integration scope

In SUMO, `vissimW74` replaces **secure-gap / safety-distance** calculation.

`vissimW74Full` is an experimental mode that also runs the translated W74
acceleration step. SUMO approximates VISSIM's seven-double state array. It
refuses the VISSIM acceleration when a one-step gap prediction falls below 2 m
and falls back to SUMO's Wiedemann result.

On Project1 it reduced per-link mean absolute speed error from **11.37 to
9.30 mph**, but still emitted one emergency-braking warning. It stays opt-in,
not default.

Lane-change, insertion and signal behavior remain SUMO.

## Not translated yet

The recovered W74 vtable has 15 methods. Still blocked:

- slot 0: destructor (not needed standalone)
- slots 1/2: state extraction via the VISSIM state iterator and callbacks
- slots 4/5: shared lifecycle/reset helpers
- slot 6: threshold setup through `FUN_180043d80`
- slot 7: closing threshold using global `ZS` and a random/edge lookup
- slot 12: wrapper around `FUN_180043cf0`
- slot 13: outer step dispatcher; its result builders are now ported, but the
  network/vehicle callback contract is still missing

These are omitted rather than guessed. Detailed evidence is under `analysis/`.

Source evidence lives outside this repository at:

- `D:\ptv-re\decomp\Simulation\functions\`
- `D:\ptv-re\decomp\Simulation\clean\w74_vtable.md`
