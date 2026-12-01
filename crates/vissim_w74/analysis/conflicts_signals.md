# Conflict areas, priority rules, signal control — VISSIM 2027 decompile inventory

Source: decompiled `Simulation.dll`, `Network.dll`, `RBCController.dll`. Addresses image-base relative. Read-only analysis.

## 1. Classes / functions table

| Address | DLL | Symbol | Role |
|---|---|---|---|
| 0x180048d40 | Sim | `HandleCrossingWithRightOfWay` | Core ROW decision for a crossing |
| 0x18004aea0 | Sim | `ConflictAreaSimulator::CheckConflictAreaGap` | Dispatch by `LaneConflictType` |
| 0x18004d910 | Sim | `CConflictAreaInteractionCrossing::HandleCrossing` | Crossing interaction state machine |
| 0x18004d250 | Sim | `CConflictAreaInteractionCrossing` ctor | Input struct |
| 0x18004f9f0 | Sim | `ConflictAreaSetApproachingVehicles::operator()` | Gather approaching vehicles |
| 0x18004ae20 | Sim | `ConflictAreaSimulator` ctor | Builds simulator state |
| 0x180052b00 | Sim | `CConflictAreaSimDataHandlerImpl::ComputePedestrianLaneConflictType` | Ped conflict classification |
| 0x180052a90 | Sim | `…ComputePedestrianTimeGapMethod` | Ped gap acceptance |
| 0x1800490f0/0x180049130 | Sim | `CConflictAreaCrossingHasRightOfWayInput` ctor/dtor | Input bundle |
| 0x180106460 | Sim | `CLaneConflictSimData::GetRightOfWay` | ROW accessor |
| 0x1802f88e0 | Sim | `CreateLaneConflictSimulationDataHandler` | Factory |
| 0x180172de0 | Sim | `CPriorityRuleSimulator::HandlePriorityTree` | Walk marker tree, apply gaps |
| 0x180171e00 | Sim | `CPriorityRuleSimulator::LookUpVehsOnPrioLeafBackwards` | Backward leaf vehicle lookup |
| 0x180172120 | Sim | `CPriorityRuleSimulator` ctor | State init |
| 0x1801704c0/0x170560/0x170d70 | Sim | `CPriorityRuleSimDataHandlerImpl` ctor/Init/Clear | Per-run sim data |
| 0x1803b23c0 | Sim | `CInternalTwoStageSignalController::Start` | Internal SC startup |
| 0x1803b24e0 | Sim | `…UpdateSignalGroups` | Group update |
| 0x1803c4a80 | Sim | `CSignalGroupSimData::SetCurrentState` | Signal group state write |
| 0x1803d0370 | Sim | `SchalteAlleSignalgeber` | Switch all signal heads |
| 0x18004dae0/0x04dc50 | Net | `CConflictArea` ctor/dtor | Network-side area data |
| 0x18004dd70/0x04dda0 | Net | `CConflictArea::GetFrontGapForVehicleType/GetRearGap…` | Per-type gap params |
| 0x18004de00 | Net | `CConflictArea::GetSafetyDistFactorForVehicleType` | Safety factor |
| 0x180053930 | Net | `CConflictAreaManager::GetConflictAreaForLinks` | Lookup |
| 0x1802356e0 | Net | `CPriorityRule` ctor | Priority rule data |
| 0x180236da0 | Net | `CPriorityRuleManager::NewConflictMarker` | Marker creation |
| 0x18024d040 | Net | `CSignalController` ctor | SC data |
| 0x18024d080 | Net | `CSignalController::GetFrequency` | Cycle frequency |
| 0x18025d280 | Net | `CSignalGroup` ctor | SG data |
| 0x18025db10 | Net | `CSignalGroup::UpdateTransitionTimings` | Transition timing |
| 0x18025e1a0 | Net | `CSignalHead` ctor | Signal head |
| 0x180034f50 | Net | `CSignalGroupBase::SetChkOutDetPortNo` | Detector port binding |
| 0x180003fa0 | RBC | `RBC::CController` / `RBC::CSequence` / `RBC::CPatternSchedule` vftables | Ring-barrier controller |

## 2. Core decisions vs data/UI glue

**Core (decisions/arithmetic):** `HandleCrossingWithRightOfWay`, `CheckConflictAreaGap`, `HandleCrossing`, `HandlePriorityTree`, `LookUpVehsOnPrioLeafBackwards`, `GetFrontGapForVehicleType`, `GetSafetyDistFactorForVehicleType`, `UpdateSignalGroups`, `UpdateTransitionTimings`.

**Data/UI glue (skip for now):** `OnIsAttributeEditable/Relevant`, `Clone`, `GetExternalKeyString`, `GetLink/SetLink/EraseLink`, `EnsureInsertionDefaults`, `CreateNew<T>`, `GetNextStatus`, `SyncedConflictAreaAttributesAreEqual`, 3D layout (`CSignalHead3D::IsVerticalSignalHead`, `GetPTLayoutIterator`), manager ctors/dtors, message/`VMessaging` logging blocks.

## 3. Field offsets / state variables

`ConflictAreaSimulator` (this): +0x08 `TKonfliktFahrzeug*`, +0x10 f64 distance, +0x18 `CDrivingBehavior*`, +0x20 bool, +0x28 `TFahrzeug*`, +0x30 f64, +0x38 → lane-conflict struct {+8/+0x10 two links, +0x18 `CLaneConflict*`, +0x20 link key}, +0x48 `DiagnosticsSingleLaneConflictInfo*`.

`ConflictAreaResult`: +0x08 f64 gap, +0x10 bool hasRightOfWay, +0x20 bool.

`CConflictAreaInteractionCrossing` (112 B): +0x18 f64, +0x40/+0x48/+0x50 f64/ptr, +0x58 `CConflictAreaBase*`, +0x60 diagnostics ptr.

`CPriorityRule`: +0xf0 f64 gap-threshold, +0xf8 f64 gap-threshold, +0x100 int SCCondition (0/1), +0xf8→…→+0x4f8 int current SC state.

`LaneConflictType` enum: 0 = crossing, 1 = merging, 2 = default (→ `FUN_18004afd0`).

## 4. Dependencies

- **Lane/link:** `CLaneConflict`, `CLaneConflictSimData`, `CVehicleLaneConflictData`, link keys (crossing uses the two links at +8/+0x10).
- **Detector:** `CDetectorSimData`; SC ports bound via `SetChkOutDetPortNo` / `GetCallingPortForInternalController`.
- **Signal group:** `CSignalGroupSimData` (current state, time-since-change), `CSignalControllerSimData`, `CInternalTwoStageSignalController`.
- **RNG:** per-vehicle only (`TEchtesFahrzeug::SetRandomNumberGenerator` / `GetRandomNumbers`); no global RNG in conflict/priority code.

## 5. Ranked port order (first 5)

1. `HandleCrossingWithRightOfWay` (0x180048d40) — **High**; pure decision + message logging; depends only on the input vtable (stub as `dyn`).
2. `CheckConflictAreaGap` (0x18004aea0) — **High**; thin dispatch; needs `CLaneConflict::GetType`.
3. `CConflictAreaInteractionCrossing::HandleCrossing` (0x18004d910) — **Medium**; enum switch, calls #1; small arithmetic.
4. `CPriorityRuleSimulator::HandlePriorityTree` (0x180172de0) — **Medium**; marker-tree iteration + gap compare vs +0xf0/+0xf8; container iteration order must match (`// determinism:`).
5. `CConflictArea::GetFrontGapForVehicleType` / `GetSafetyDistFactorForVehicleType` — **High**; pure per-type lookups (mirror W74 per-class offsets).

## 6. What cannot be recovered

- **RBCController.dll names**: all 2,018 functions are `FUN_*`; only `RBC::CController/CSequence/CPatternSchedule/CRBCException` vftable tags survive — VAP/ring-barrier internals need string-based re-naming.
- **dynamic_cast** runtime type checks: only where a type flag (e.g. `IsInternalSignalController`) guarantees the cast.
- UI/attribute-editing, 3D layout, and DDE/external-signal-control (`ExitDDEForExternalSignalControl`) glue.
- Exact stochastic gap terms: RNG is per-vehicle, but the distribution draw sites inside conflict code are not yet localized.
