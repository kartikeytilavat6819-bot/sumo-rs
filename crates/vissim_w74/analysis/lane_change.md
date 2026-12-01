# Lane change — VISSIM 2027 decompile inventory

Source: decompiled `Simulation.dll` (Ghidra). Addresses are image-base relative.
Core lane-change logic lives in the anonymous namespace `_anon_EBAD89BA`; almost no free
function survives as an exported symbol — only `std::function` type descriptors
(`_Func_impl_no_alloc<...>`) and `critical_assert_impl::PostAssert` strings with source line
numbers. Names below are recovered from those.

## 1. Classes / functions

| Address | Symbol (recovered) | Role |
|---|---|---|
| 0x1801db2a0 | `WunschSpwRichtung(TEchtesFahrzeug&,bool,bool*,bool*)` | **Desired lane direction** → `LaneChangeDirection`. THE decision entry |
| 0x1801dc040 | `IsAdjacentLaneWorseRegardingExplicitLaneChange` | Explicit (mandatory) LC: is neighbour lane worse |
| 0x18005e890 | `GetLaneChangeDirectionTieBreakerForInsideMergeLane` | Merge-lane tie-break |
| 0x1801e4120 | `BerechneStreckeFunctions::AdjacentVehiclePrefersOurLane` | Cooperative neighbour intent |
| 0x1801e38e0 | `BerechneStreckeFunctions::GetZipperMergingData` | Zipper-merge / cooperation |
| 0x180069600 | `DesiredYPosOnLaneCalculator::DesiredYPosOnLane` | **Lateral target** position on lane |
| 0x1801e1a30/50 | `GetLateralDistanceToMoveForLaneChangeInCurrentTimeStep` | Lateral step size |
| 0x180210d90 | `LaneChangeDistanceScaleFactor` | LC distance scale factor |
| 0x1801ac1b0/1d0 | `FzWechseltSpur_WinnerALCModel` (lambdas) | **Execute/cancel LC** (Winner ALC model) |
| 0x1801aad80 | `GetFirstRelevantVehicle` (WinnerLaneChange.cpp) | Pick target vehicle |
| 0x1801ab310 | `DoesFrontVehicleAllowLaneChange` | Gap acceptance (front) |
| 0x1801abca0/cc0/ce0 | `RearAdjacentVehicleReachesFrontVehicleEarlierThanRealVehicleDoes` | Rear-gap acceptance |
| 0x1801ab2f0 | `CanFinishLaneChangeBeforeReachingAdjacentFrontVehicle_AndDoesntHaveToBrakeTooHard` | Feasibility check |
| 0x1801ac390 | `ShouldCancelBecauseOfVehiclesFrom2ndNextLane` | Cancel decision |
| 0x1801ac810 | `MustCancelOngoingLaneChange_WinnerALCModel` | Cancel decision |
| 0x1801e8e20 | `BerechneStreckeFunctions::CancelLaneChangeByRevertingFor` | Cancel/revert |
| 0x1801ea890 | `…GetFirstBlockingVehicleForLaneChangeCancel` | Blocking vehicle lookup |
| 0x1801dd790/7b0 | `FzWechseltSpurFunctions::calc_rel_nhm` | Relative gap calc |
| 0x1801de0e0 | `FzWechseltSpurFunctions::CPedestriansInLaneConflictGapsNextToVehicle` | Pedestrian gap in LC path |
| 0x180250930 | `drivermodel_interaktion(...)` (~184 lambdas) | **Per-vehicle driver-model entry** (inlined LC) |
| 0x1801ec0e0 | `BerechneStrecke` (inlined, 1000+ lines) | Longitudinal+lateral movement, calls LC |
| 0x180189990 | `CVehicleLaneInfoConcretizer::Concretize` | Assemble `CConcreteLaneInformation` (glue) |
| 0x1801dc040/0x1801eace0 | `AktSpurInfoForRealVehicle` | Current-lane info snapshot (glue) |
| 0x180086800/0x180212550 | `AktSpurInfoIgnoringLnChgDistributions` | Lane info without LC distributions |
| 0x180189990/0x180210f10 | `CLaneChangePositionDistribution` | LC position distribution |
| 0x1800be220/560/800 | `Init/ExitLaneChangesOutput`, `WriteLaneChangesData` | Measurement glue (not core) |

## 2. Core decisions vs glue

**Core (port faithfully):** `WunschSpwRichtung` (which side, if any, is desired); the Winner-ALC
gap-acceptance set (`DoesFrontVehicleAllowLaneChange`, `RearAdjacentVehicleReaches…`,
`ShouldCancelBecauseOfVehiclesFrom2ndNextLane`, `MustCancelOngoingLaneChange`); `FzWechseltSpur`
(execute/cancel/revert); `DesiredYPosOnLane` (lateral target); `IsAdjacentLaneWorse…` (explicit LC).

**Glue (structural, port if needed for the above to compile):**
`AktSpurInfoForRealVehicle` / `AktSpurInfoIgnoringLnChgDistributions` /
`CVehicleLaneInfoConcretizer` (build lane-info structs fed to the decision); `calc_rel_nhm`;
`CLaneChangePositionDistribution` / `LaneChangeDistanceScaleFactor`; the lane-changes *output*
functions (pure measurement).

## 3. Field offsets (read/written)

- `TEchtesFahrzeug` (vehicle):
  - `+0x10` double — longitudinal position along lane.
  - `+0x20` `CExtendedLinkSequence*` — current link/lane chain (`**(+0x20)` → `CLink` at `+0x18`).
  - `+0x50` byte — current lane index (see `SetLaneIndexOneBased` @0x1801182c0).
  - `+0x688` u64 — LC state: low 32 = desired/target lane index, high 32 = ongoing-LC flag(s).
- `CDrivingBehavior`:
  - `+0x188` int — lane-change / overtaking mode enum (values 3..4 gated in `DesiredYPosOnLane`).
  - `+0x18c` pointer — companion limit/threshold object.
  - Methods: `OvertakingIsPossible`, `IsAutomaticLaneChangeActive`, `IsSafetyDistFactorSignalActive`,
    `HasLaneChangeSpeedDifference`, `HasLaneChangeDurationDistribution`.

## 4. Dependencies

- **RNG:** `ILaneInfoConcretizer::StochasticChoiceMode` (std::function callback wrapping
  `CSimulationRNG`) drives stochastic lane choice; thread-local/stream order opaque.
- **Network:** `CLane`, `CLink`, `CLinkBehaviorType`, `CExtendedLinkSequence`, `CLaneInformation`,
  `CLaneChangePositionDistribution`, `CNetwork`.
- **Conflict areas / pedestrians:** `CLaneConflict`, `CLaneConflictSimData`,
  `CPedestriansInLaneConflictGapsNextToVehicle`.
- **Signals:** `CDrivingBehavior::IsSafetyDistFactorSignalActive`.
- **Cooperation:** zipper merge (`GetZipperMergingData`), overtaking
  (`OvertakingOnSameLaneIsPossible`, `CVehClassLateralBehaviorBase::SetOvertakeLeft/Right`).

## 5. Ranked port order (first 5)

1. `WunschSpwRichtung` (0x1801db2a0) — standalone body, reads `+0x50/+0x20/+0x688`. **High**.
2. `DesiredYPosOnLane` (0x180069600) — named, own body. **High**.
3. Winner-ALC gap checks (`DoesFrontVehicleAllowLaneChange`,
   `RearAdjacentVehicleReachesFrontVehicleEarlierThanRealVehicleDoes`,
   `ShouldCancelBecauseOfVehiclesFrom2ndNextLane`) — localized logic. **Medium-high**.
4. `IsAdjacentLaneWorseRegardingExplicitLaneChange` + `GetLaneChangeDirectionTieBreakerForInsideMergeLane`. **Medium**.
5. `CVehicleLaneInfoConcretizer::Concretize` (0x180189990) — prerequisite glue. **Medium**.

## 6. What cannot be recovered

- Free functions are in an anonymous namespace; **no exported symbols** — only `_Func_impl_no_alloc`
  RTTI/type descriptors and assert strings. Bodies are heavily **inlined** into monoliths
  (`drivermodel_interaktion` @0x180250930 ~184 lambdas; `BerechneStrecke` @0x1801ec0e0). Function
  boundaries must be reconstructed from assert line numbers + lambda descriptors.
- **No PDB loaded** (Ghidra reports load state unknown) — original parameter names/types and
  exact enum values are lost; `LaneChangeDirection` and the `+0x188` mode enum are inferred.
- Exact **RNG stream/seed mapping** for `StochasticChoiceMode` is opaque; reproducing bit-exact
  stochastic lane choice is not possible from the decompile alone.
- The default (rule-based) `FzWechseltSpur` vs `FzWechseltSpur_WinnerALCModel` dispatch site is
  only partially visible (both bodies inlined); the model-selection switch is inferred.
