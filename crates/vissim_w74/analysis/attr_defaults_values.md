# P1 — VISSIM attribute default values (CANMDefaults, 2025 build)

Build: `Network.dll` 2025.0.11.0 (PTV Vissim 2025 SP11), decompile `D:\ptv-re\decomp\from_vm\Network\functions\`
(index sha256 `294ca2c6…`, per `from_vm/INDEX.md`). Wave 1 searched `NetworkAttrIF`, which holds only the
getter/setter bindings; the values are in `Network.dll`, so this wave traced the constructors and initializers there.

Confidence tags: **PROVEN** = literal constants in a concrete initializer, cross-checked. **LIKELY** = one consistent
reference, no contradiction. **GUESS** = inferred; assumptions stated.

## Summary (four priority items)

| # | Attribute | Value (as stored) | Units | Confidence |
|---|---|---|---|---|
| 1 | MaxAccelerationFunction (new function's default points) | `(0, 6.0, 5.0, 7.0)`, `(160, 0, 0, 0)` — `(speed, nominal, min, max)` | km/h (speed), m/s² (accel) | Values PROVEN; field meaning LIKELY; **not** linked to per-category `CANMDefaults` (NOT FOUND) |
| 2 | MaxDecelerationFunction (new function's default points) | `(0, -9.0, -10.0, -8.0)`, `(160, -1.0, -2.0, 0)` — `(speed, nominal, min, max)` | km/h, m/s² | Values PROVEN; field meaning LIKELY; per-category link NOT FOUND |
| 3 | StandstillDistance (default, per CDrivingBehavior) | candidate `2.0 m` at byte `+0x38` (also `2.0` at `+0x40`, `3.0` at `+0x48`) | m | **GUESS** — setter not located, so the field is not bound |
| 4 | LookAheadDistMin / LookAheadDistMax | Min `0.0` at `+0xa0` (PROVEN initializer); Max `250.0` at `+0xa8` | m | Min: PROVEN (initializer, offset bound by setter). Max: **GUESS** (offset not bound) |

Lane-change distributions (priority 4 in the task): no literal default found. See the dead ends.

## 1. MaxAccelerationFunction — default points

**Source:** `from_vm/Network/functions/180068dd0.c:20-50`, `EnsureInsertionDefaults<CDesAccelerationFunction>`.
The file's own header (lines 17-18) also lists `EnsureInsertionDefaults<CMaxAccelerationFunction>` at the same
address, so the Desired and Max acceleration functions share this code (identical-code folding). Their defaults are
the same.

Initializer (runs only if the function's point container at `this+0x30` is empty, lines 21-22):

| Point | `+0x08` (speed) | `+0x10` | `+0x18` | `+0x20` | Decode |
|---|---|---|---|---|---|
| A | `0.0` | `0x4018…` = **6.0** | `0x4014…` = **5.0** | `0x401c…` = **7.0** | line 23-27 |
| B | `0x4064…` = **160.0** | `0` = **0.0** | `0` = **0.0** | `0` = **0.0** | line 36-41 |

All values were decoded from the IEEE-754 hex and checked against the decimal form.

**Field meaning (LIKELY):**
- `+0x08` = speed (sort key: point A is inserted first, speed 0; B is at 160). Unit km/h is GUESS.
- `+0x10` = nominal max acceleration at that speed.
- `+0x18` = min, `+0x20` = max. Evidence: `min ≤ nominal ≤ max` holds at both points. `CMaxAccelerationFunction`'s
  ctor (`18014be70.c:25`) builds a `CachedFunctionWithYRangeImpl`, which fits a Y-range (min/max) concept.
  The class layout `CAccelerationFunctionDataPoint` (`1800179b0.c`) zeroes four doubles at `+0x08..+0x20`.

**Where the function gets used (from the getter, wave 1):** `180045390.c:23-26` binds `CANMDefaults::(VehicleCategory)`
→ `CMaxAccelerationFunction*`. So these points are the *initial* contents of a new function. Whether the per-category
ANM defaults start from them was NOT established (see dead ends).

## 2. MaxDecelerationFunction — default points

**Source:** `from_vm/Network/functions/18014e830.c:18-48`, `EnsureInsertionDefaults<CMaxDecelerationFunction>`.
Same empty-container guard (line 19), same layout.

| Point | `+0x08` (speed) | `+0x10` | `+0x18` | `+0x20` | Decode |
|---|---|---|---|---|---|
| A | `0.0` | `0xc022…` = **-9.0** | `0xc024…` = **-10.0** | `0xc020…` = **-8.0** | line 21-25 |
| B | `0x4064…` = **160.0** | `0xbff0…` = **-1.0** | `0xc000…` = **-2.0** | `0` = **0.0** | line 35-39 |

Invariant `min ≤ nominal ≤ max` holds at both points (-10 ≤ -9 ≤ -8; -2 ≤ -1 ≤ 0). Field meanings are the same LIKELY
reading as item 1.

## 3. StandstillDistance — NOT PROVEN (GUESS)

**Constructor:** `from_vm/Network/functions/180a76a30.c` is `CDrivingBehaviorBase`'s base constructor (called by
`CDrivingBehavior::CDrivingBehavior`, `18008c7b0.c:10`). It writes raw doubles by index (`param_1[n]` = byte `+0x8n`).

Relevant initializers:
- `param_1[7]` (`+0x38`) = `0x4000000000000000` = **2.0**
- `param_1[8]` (`+0x40`) = `0x4000000000000000` = **2.0**
- `param_1[9]` (`+0x48`) = `0x4008000000000000` = **3.0**
- `param_1[10]` (`+0x50`) = **1.5**, `param_1[11]` (`+0x58`) = **4.0**, `param_1[12]` (`+0x60`) = **-8.0** ...

**Why GUESS:** the NetworkAttrIF wrapper `FUN_180098b50` (setter) and `FUN_180098a80` (getter) take an unnamed member
function (`SetStandstillDistance_exref`), and the setter body was NOT located. The values `2.0 / 2.0 / 3.0` match the
Wiedemann-74 triple (ax = standstill distance 2.0 m, bx_add 2.0 m, bx_mult 3.0 m) and so are plausible for
StandstillDistance. The tuple alone does not bind the name to offset `+0x38`. Confirming it needs the setter's offset.

## 4. LookAhead

**LookAheadDistMin — PROVEN initializer:** `180a76a30.c:29` writes `param_1[0x14] = 0` → byte `+0xa0` = **0.0 m**.
The setter `SetLookAheadDistMin` (`180a79bf0.c:13`) writes `*(double*)(this+0xa0)`, which matches. So the offset is bound.
Caveat: this is the value every new `CDrivingBehavior` starts with; ANM defaults could override it (not checked).

**LookAheadDistMax — GUESS:** `180a76a30.c:30` writes `param_1[0x15] = 0x406f400000000000` = **250.0** at byte `+0xa8`,
next to Min. VISSIM's documented default is max 250 m, which fits. The Max setter was NOT located, so the offset is
unbound. Wave-1 registration: `180061fe0.c:3048` (`SetLookAheadDistMax_exref`).

## Other constructor-set defaults (context, not priority)

From `180a76a30.c` (same ctor, unbound to names):
- `+0x78` (index 0xf) = 11.44; `+0x80` = 0.25; `+0x88` = 3.5; `+0x90` = 1.5 — look like Wiedemann-99 CC6..CC9 (11.44, 0.25,
  3.5, 1.5). The `-8.0 / -0.35 / 0.35` triple at `+0x60..+0x70` looks like CC3..CC5. All GUESS.
- `param_1[0x3c]` (`+0x1e0`) and `param_1[0x4f]` (`+0x278`): empty `CKeyCompositionContainer<CVehClassLateralBehavior>`
  and `<CVehClassFollowingBehavior>` vtables set by the ctor, with no per-element literals there.

## Dead ends (do not repeat)

1. **NetworkAttrIF** (`from_vm/NetworkAttrIF/functions`): only registrations and exrefs, no literals (confirmed again).
2. **CANMDefaults ctor** (`1800175e0.c`) builds empty `CKeyCompositionContainer<CVehicleCategoryANMDefaults>` and
   `<CANMDefaultDrivingBehavior>` containers. No per-category values are set in code.
3. **CVehicleCategoryANMDefaults ctor** (`1802913d0.c`) sets only a flag and zeros; it creates no max/des function.
   So the per-category MaxAccel/MaxDecel functions are **not** populated in code. They are probably loaded from ANM
   data (`IMPORTEXPORTGUI.DLL::ANMDefaultImportOptions`, a VISSIM import option, not decompiled).
   **Per-category MaxAccel/MaxDecel values: NOT FOUND.**
4. **Setter for StandstillDistance** not found: a full-folder grep of `Network/functions` for `StandstillDistance`
   timed out (64k files). Name index (`from_vm/Network/decompile-index.json`) has only `SetStandstillDistanceIsFix`
   (`180a7a1e0.c`) and `IsStandstillDistanceIsFixActive` (`18008d750.c`). The neighborhood `180a5xxxx–180a7xxxx` was
   checked by header: only `SetLookAheadDistMin` and `SetStandstillDistanceIsFix` appear. Not found there.
5. **SetLookAheadDistMax**: not in the index or the `180a5–180a7` neighborhood. Not found.
6. **Callers of `EnsureInsertionDefaults<CMax*>`**: not traced. Greps scoped to the six likely insert/create files
   found nothing, and a wide grep over `18*.c` timed out. The insert command is `CMaxAccelerationFunctionInsertCmd`
   (`180622fd0.c`), not yet read. This matters for whether the defaults apply on user insertion or on load.
7. **Lane-change distributions (priority 4)**: names found (`SetLaneChangeRule` `180a71c30.c`,
   `SetLaneChangeDurationDistribution` `180a7a7e0`, `GetLaneChangeDistanceDistribution` `180ab7ca0`), but the default
   values were NOT read. The `CDrivingBehaviorBase` ctor creates only empty containers for these. **NOT FOUND.**
8. **Index caveat:** many functions in `from_vm/Network/decompile-index.json` are unnamed (`FUN_…`), so name lookup misses
   some setters. Address-neighborhood scans through headers are the fallback.

## Notes for P2 and later waves

- The priority values for P2's fix are items 1 and 2 (points as above). Their **speed unit (km/h)** and **field meaning**
  are GUESS / LIKELY. Verify with one simulation run before relying on them.
- The two accel and decel functions are the *new-function* defaults, not the per-category ANM defaults. Do not
  apply them as per-category VISSIM defaults until the insertion path and ANM import (dead ends 3, 6) are confirmed.
- `attr_defaults.md` (wave 1) listed `180a79bf0` as "file not located". It is at
  `from_vm/Network/functions/180a79bf0.c` and is now read.

## Per-category defaults (wave 3)

Build and corpus as in the sections above (`Network.dll` 2025, `from_vm\Network\functions`, `from_vm\NetworkAttrIF\functions`, `from_vm\Simulation\functions`). Line numbers refer to the decompile files.

| # | Attribute | Resolved item | Value (units) | Confidence |
|---|---|---|---|---|
| 1 | LookAheadDistMax at `+0xa8` | Offset binding | not bound; Max setter body not found | **GUESS** (adjacency only) |
| 1b | LookAheadDistMax initial value | ctor literal `180a76a30.c:30` | 250.0 m | **LIKELY** (ctor literal; per-category ANM override not checked) |
| 2 | Per-category `CANMDefaults` numeric values | none in code | NOT FOUND | - |
| 3 | LaneChangeRule default | `SetLaneChangeRule` writes `+0xf8` (`180a71c30.c:13`); ctor `180a76a30.c:40` | enum value `1` (enum member name not decoded) | **PROVEN** (offset and value); name unknown |
| 3 | LaneChangeDurationDistribution default | `SetLaneChangeDurationDistribution` writes `+0x3b0` (`180a7a7e0.c:13`); ctor `180a76a30.c:153` | `null` (no distribution) | **PROVEN** (ctor) |
| 3 | LaneChangeDistanceDistribution | per-link map, not a CDrivingBehavior default | NOT FOUND | - |
| 3 | LaneChangeDistancePerLane | no index hit | NOT FOUND | - |
| 4 | StandstillDistanceIsFix default | `SetStandstillDistanceIsFix` writes `+0x208` (`180a7a1e0.c:10`); ctor `180a76a30.c:83` | `false` | **PROVEN** (ctor and setter) |
| - | StandstillDistance | still unbound | 2.0 m (candidate) | **GUESS** (unchanged from wave 1) |

### 1. LookAheadDistMax (`+0xa8`): not proven

- **Min is bound, Max is not.** `SetLookAheadDistMin` (`180a79bf0.c:13`) writes `this+0xa0`, and the ctor writes `0` there (`180a76a30.c:29`). Min is PROVEN.
- **Max registration.** `180061fe0.c:3048-3054` registers `SetLookAheadDistMax_exref` through the setter wrapper `FUN_180098b50`, with the getter wrapper `FUN_180098a80` and getter pointer `0x800196b0`. The Min block (`180061fe0.c:3073-3079`) uses the same wrappers with `0x8005f4c0`. Neither getter pointer matches an index address (`180196b0` and `1805f4c0` are absent; `180b196b0` is `CPedestrianRampTypeInfo::GetEventGroup`, a different function).
- **Literal-store scan.** I scanned all 63,998 `.c` files in `from_vm\Network\functions` for stores to `+ 0xa8)` and `[0x15]`. There are 63 hits. None is a `CDrivingBehaviorBase` double setter. The nearest is `CManagedLanesFacilityBase::SetAvgSpeedGP` (`180a60d00.c:16`), which is a different class.
- **Caller lead, not evidence.** `from_vm\Simulation\functions\18003a0c0.c:13` is named `CConflictAreaSimDataHandlerImpl::UpdatedMaxVehicleLength` and calls `CDrivingBehaviorBase::SetLookAheadDistMax(*(this+0x50), param_1)`. The function is an indirect-jump thunk (Ghidra: "Could not recover jumptable", "Treating indirect jump as call"), so the callee name is unverified. The semantics also conflict: a conflict-area updater would be setting a max look-ahead distance to a vehicle length. Do not use it to bind the offset.
- **Why not PROVEN.** None of the three binding kinds is available: no named getter reads `+0xa8`, the Max setter body is not found, and no registration-table entry gives the offset. The value 250.0 at `+0xa8` is the ctor literal next to the proven Min at `+0xa0`, and it matches VISSIM's documented default of 250 m. That is consistent, but not proof.

### 2. Per-category `CANMDefaults`: not in code

- **Lookup path.** `CANMDefaultsBase::GetANMDefaultDrivingBehavior` (`180a4f9f0.c:43-44`) returns the container at `CANMDefaultsBase+0x58`. The container is keyed by the enum `ANMDrivingBehaviorDefaultType`.
- **The stored object holds no numbers.** `CANMDefaultDrivingBehavior` has `+0x8 = 0` and `+0x10 = enum` (default `1`): `1800174e0.c:9-11`, `180017500.c:12-14`, factory `1806c1060.c:19-20`, setter `1804f5760.c:22`. The per-category numeric parameters (StandstillDistance, LookAhead, SafetyDistance, the max functions) are therefore not stored in this object.
- **Vehicle-category object.** Factory `1806c1010.c:18-27` zeros `+0x8, +0x10, +0x18, +0x20, +0x28, +0x38, +0x40` and sets `+0x30 = 1`. It creates no function. This is a second reference for wave-1 dead end 3.
- **Import path.** `CANMDefaultsManagerBase::ReplaceANMDefaultDrivingBehavior` (`1806c1d90.c:22-36`) takes an external `std::vector<CANMDefaultDrivingBehavior*>` and inserts it into the container at `CANMDefaults+0x58`. So the values arrive from a loader that is not in the decompile.
- **Unverified lead.** `CDrivingBehavior::CDrivingBehavior` (`18008c7b0.c:10`) calls the base ctor `FUN_180a76a30` with no arguments (decompile drop). The base ctor's literal table could be the template for enum value `1`. No enum dispatch was found in that ctor, so this is not established.

### 3. Lane-change defaults

- **LaneChangeRule.** `SetLaneChangeRule` (`180a71c30.c:13`) writes `+0xf8`. The ctor writes `int 1` at `param_1[0x1f]` = `+0xf8` (`180a76a30.c:40`). The offset and value are PROVEN. The enum member for `1` was not decoded.
- **LaneChangeDurationDistribution.** `SetLaneChangeDurationDistribution` (`180a7a7e0.c:13`) writes the `CTimeDistribution*` at `+0x3b0`. The ctor writes `0` there (`180a76a30.c:153`). Default is null, meaning no distribution. PROVEN.
- **LaneChangeDistanceDistribution.** `GetLaneChangeDistanceDistribution` (`180ab7ca0.c`) is a `CLinkBase` method. It looks up a map at `CLinkBase+0x150` keyed by `CVehicleClass`. The data is per link and per vehicle class, not a `CDrivingBehavior` default. NOT FOUND.
- **LaneChangeDistancePerLane.** No index hit. NOT FOUND.
- **Unbound literals.** The ctor literals at `param_1[0x18..0x30]` (for example `150.0`, `0.6`, `100.0`, `-1.0`, `-4.0`) sit near the lane-change block. No setter reads them, so they are not attributed.

### 4. Insertion initializer (`180a76a30.c`): what it sets

The ctor is `CDrivingBehaviorBase`'s base constructor. It is the closest thing to a new-vehicle default found so far. Bound items:

| Offset | Ctor line | Value | Bound to | Confidence |
|---|---|---|---|---|
| `+0x0c` | 9 | `int param_2` (id) | ctor argument | PROVEN (argument) |
| `+0x38, +0x40, +0x48` | 16-18 | `2.0, 2.0, 3.0` | StandstillDistance candidate | GUESS |
| `+0xa0` | 29 | `0.0` | LookAheadDistMin | PROVEN |
| `+0xa8` | 30 | `250.0` | LookAheadDistMax (unbound) | LIKELY |
| `+0xf8` | 40 | `int 1` | LaneChangeRule | PROVEN offset |
| `+0x208` | 83 | `false` | StandstillDistanceIsFix | PROVEN |
| `+0x3b0` | 153 | `null` | LaneChangeDurationDistribution | PROVEN |
| `+0x460` | 175 | `param_3` (ctor argument) | unknown owner | PROVEN (argument) |

Other unbound literals in the same ctor: `+0x24c = int 99` (line 92), `+0x2c4 = int 7` (line 115), and the `+0x78, +0x80, +0x88, +0x90` values `11.44, 0.25, 3.5, 1.5` (CC6-9 guess, unchanged from wave 1).

**Not examined:** the literal block at `param_1[0x62..0x8a]` looks like a per-class parameter table, possibly for `CDrivBehavVehClassSpeedMisestDistr` (ctor `18008c020`). I did not check that.

### Dead ends (do not repeat)

1. **Literal store to `+0xa8` in `Network\functions`.** The scan over 63,998 files matched 63 functions. None is the `CDrivingBehaviorBase` setter. Do not rescan the same pattern. The setter may be a thunk or spelled differently.
2. **Getter pointers `0x800196b0` and `0x8005f4c0`** (`180061fe0.c:3048-3079`). They match no index address.
3. **`18003a0c0.c` (`UpdatedMaxVehicleLength`).** Indirect-jump thunk; the callee name is not reliable.
4. **Callers of `ReplaceANMDefaultDrivingBehavior`** (the loader). Not found in the index. Full-folder scans time out.
5. **`CLinkBase::GetLaneChangeDistanceDistribution`** (`180ab7ca0.c`). It is per-link data, not a default.

### Next wave

- Resolve `SetLookAheadDistMax_exref` to an address. Try the VISSIM250 import/export table or the exref resolution, not the decompile name search.
- Find the ANM import loader (`IMPORTEXPORTGUI.DLL::ANMDefaultImportOptions`, or the caller of `ReplaceANMDefaultDrivingBehavior`). It holds the per-category values.
- Decode the `ANMDrivingBehaviorDefaultType` enum, and check whether the `CDrivingBehavior` ctor branches on it.
- Decode the `LaneChangeRuleType` enum member for value `1`.
