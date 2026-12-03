# P1 — VISSIM attribute defaults (NetworkAttrIF, 2025 build)

Scope: `D:\ptv-re\decomp\from_vm\NetworkAttrIF\functions\` (17,153 functions), with sibling folders
`Simulation2025`, `AttributeDataSource`, `Network`, `VISSIM250exe` checked by name.

**Bottom line: no default value for any of the 14 attributes was found as a literal.** The registration
code is generic get/set plumbing. Defaults are not stored next to the attribute names; they come from
per-vehicle-category ANM defaults data (`CANMDefaults`), which is looked up at runtime, not set in code.

## Where the attributes are registered (NetworkAttrIF)

These are the setter/has/erase/getter bindings. None of them carries a numeric default.

| Attribute | Registration evidence |
|---|---|
| StandstillDistance | `180061fe0.c:4194` (`SetStandstillDistance_exref`), wrapper `FUN_180098b50` / `FUN_180098a80` (double get/set on `CDrivingBehavior`) |
| StandstillDistanceIsFix | `180061fe0.c:4211` |
| StandstillSafetyDistance | `180061fe0.c:1252` (`SetACC_StandstillSafetyDistance`) |
| LookAheadDistMin | `180061fe0.c:3073` |
| LookAheadDistMax | `180061fe0.c:3048` |
| LaneChangeDurationDistribution | `180061fe0.c:2957-2965` (set/erase/has); `180061f50.c:14` |
| LaneChangeRule | `180061fe0.c:2985, 2999-3005` (set, enum `LaneChangeRuleType`), `3025-3031` (get) |
| MaxAccelerationFunction | getter `180045390.c:23-26` binds `CANMDefaults::(VehicleCategory)` → `CMaxAccelerationFunction*`; accessor `180334280` (offset only) |
| MaxDecelerationFunction | getter `180045230.c:23-26` binds `CANMDefaults::(VehicleCategory)` → `CMaxDecelerationFunction*`; accessor `1803342a0` |

Generic plumbing, all `CDrivingBehavior`:
- `FUN_180098a80` (`180098a80.c`) — double getter wrapper. No literal.
- `FUN_180098b50` (`180098b50.c`) — double setter wrapper. No literal.

## Per attribute

| Attribute | Default | Evidence | Confidence |
|---|---|---|---|
| SafetyDistanceGross | not found | Only seen as the Network index entry `GetSafetyDistanceGross`; the file at that address did not match (see Caveats) | NOT FOUND |
| SafetyDistanceNet | not found | Same as above (`GetSafetyDistanceNet`) | NOT FOUND |
| StandstillDistance | not found | Registration `180061fe0.c:4194`; no literal next to it | NOT FOUND |
| StandstillDistanceIsFix | not found | Registration `180061fe0.c:4211`; no literal | NOT FOUND |
| StandstillSafetyDistance | not found | Registration `180061fe0.c:1252`; no literal | NOT FOUND |
| LookAheadDistMin | not found | Registration `180061fe0.c:3073`; Network index also lists `SetLookAheadDistMin` at `180a79bf0` (file not located) | NOT FOUND |
| LookAheadDistMax | not found | Registration `180061fe0.c:3048` | NOT FOUND |
| LookAheadDistanceOvertaking | not found | No hit in NetworkAttrIF/functions | NOT FOUND |
| MaxAccelerationFunction | not found (no data-point table) | Default is per-vehicle-category from `CANMDefaults`, `180045390.c` | NOT FOUND |
| MaxDecelerationFunction | not found (no data-point table) | Default is per-vehicle-category from `CANMDefaults`, `180045230.c` | NOT FOUND |
| LaneChangeDistanceDistribution | not found | No hit in NetworkAttrIF/functions | NOT FOUND |
| LaneChangeDurationDistribution | not found | Set/has/erase at `180061fe0.c:2957-2965`, `180061f50.c:14`; no literal | NOT FOUND |
| LaneChangeDistancePerLane | not found | No hit in NetworkAttrIF/functions | NOT FOUND |
| LaneChangeRule | not found | Set/get at `180061fe0.c:2985-3031`; enum type only, no default value | NOT FOUND |

No PROVEN or LIKELY defaults were found.

## Function table (items 9 and 10)

Not found. There is no point list to reproduce.

## Where defaults probably live (not yet read)

- **`CANMDefaults` / `CANMDefaultsBase` data.** Accessors are `GetAttrIFANMDefaults` (`180334a00`) and
  `GetAttrIFANMDefaultDrivingBehavior` (`180334a30`). The ANM defaults iterator is in
  `CANMDefaultsANMDefaultDrivingBehaviorIterator` (`180003540.c`). The numbers are likely in the data
  behind this (a VISSIM resource or default table), which is not in the decompile.
- **`CDrivingBehavior` construction.** The class exists in `Network` and `AttributeDataSource`
  (`AttributeDataSourceImpl<CDrivingBehavior>`). Its constructor was not found by name in the index.
- **`CMaxAccelerationFunction` construction.** Constructors were not found by name in `NetworkAttrIF`.

## Caveats

- The `Network` index entries (`GetSafetyDistanceGross` at `180b67980`) point at addresses whose
  files are a different function (`CPedestrianRoutingDecisionPartialBase::operator<`). The index
  and the file set do not line up, so those two rows are unverified.
- Searches were scoped to the named folders. Searches across `D:\ptv-re\decomp` as a whole hit the
  time limit or matched nothing.
- Only the 2025 build (`NetworkAttrIF`, `Simulation2025`, `VISSIM250exe`) was searched. `Network`
  and `AttributeDataSource` carry no build label in their paths.

## Summary

| attribute | default | confidence |
|---|---|---|
| SafetyDistanceGross | — | NOT FOUND |
| SafetyDistanceNet | — | NOT FOUND |
| StandstillDistance | — | NOT FOUND |
| StandstillDistanceIsFix | — | NOT FOUND |
| StandstillSafetyDistance | — | NOT FOUND |
| LookAheadDistMin | — | NOT FOUND |
| LookAheadDistMax | — | NOT FOUND |
| LookAheadDistanceOvertaking | — | NOT FOUND |
| MaxAccelerationFunction | — | NOT FOUND |
| MaxDecelerationFunction | — | NOT FOUND |
| LaneChangeDistanceDistribution | — | NOT FOUND |
| LaneChangeDurationDistribution | — | NOT FOUND |
| LaneChangeDistancePerLane | — | NOT FOUND |
| LaneChangeRule | — | NOT FOUND |
