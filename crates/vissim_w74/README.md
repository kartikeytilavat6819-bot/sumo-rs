# VISSIM Wiedemann 74 translation

Readable Rust translations from VISSIM 2027 `Simulation.dll` decompilation.

## Translated

| Address | Symbol | Rust |
|---|---|---|
| `0x18003faa0` | `ICarFollowingModel::Create` | `CarFollowingModel::from_vissim_id` |
| `0x180042ef0` | `CWiedemann74InteractionModel::ApproximateGrossSafetyDistance` | `approximate_gross_safety_distance` |
| `0x180043780` | `CWiedemann74InteractionModel::GetW74axAddInternal` | `get_w74_ax_add_internal` |
| `0x180385db0` | `ComputeAccelerationOfPlatoonFollowerVehicle` | `platoon::compute_acceleration_of_platoon_follower_vehicle` |
| `0x180386360` | `CMotionCalculatorForLastVehicleOfPlatoonPartImpl::ComputeAccelerationOfLastVehicleTowardsDesiredGap` | `platoon::compute_acceleration_of_last_vehicle_towards_desired_gap` |

## Not translated yet

The recovered W74 vtable has 15 methods. The remaining methods include the acceleration step, action-state selection, result construction, and object lifecycle. Their field semantics are not fully recovered, so they are intentionally omitted rather than guessed.

Source evidence lives outside this repository at:

- `D:\ptv-re\decomp\Simulation\functions\`
- `D:\ptv-re\decomp\Simulation\clean\w74_vtable.md`
