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
