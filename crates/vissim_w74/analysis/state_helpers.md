# Wiedemann-74 state helpers (decompiled analysis)

Scope: read-only analysis of five VISSIM 2027 functions. Direct `FUN_*` callees only; nested calls noted in callee summaries. UNPROVEN marks guesses.

## 0x180042d40

| Callee | Observed behavior | Confidence |
|---|---|---|
| FUN_1800437e0 | Standstill/gap distance from driving behavior (+vehicle type branch) | Medium |
| FUN_18003fc60 | Abs relative distance between two edges minus offsets | Medium |
| FUN_180043990 | Fills 4 doubles (base, accel, factor, total) into output | Medium |

Fields: param3 is a state iterator struct: `[0]` leading edge, `[1]` trailing edge, `[4]`/`[5]` position getters, `[6]` context, `[8]` byte flag; edge+0x5dd direction flag. Output param2: `[0]` distance, `[1]` gap, `[2..5]` from 0x180043990, `[6]` position delta, `[7]` byte 0. Translatable: no — needs state struct, vtable callbacks, driving behavior. Missing: Rust types for iterator/state struct and callbacks.

## 0x180042e40

| Callee | Observed behavior | Confidence |
|---|---|---|
| FUN_1800437e0 | As above | Medium |
| FUN_180043990 | As above (into 24-byte local + local_20) | Medium |

Returns `local_20` = 4th double from 0x180043990 (total distance) — UNPROVEN. Translatable: no — same blockers as 0x180042d40.

## 0x1800430a0

| Callee | Observed behavior | Confidence |
|---|---|---|
| FUN_180043d80 | Computes spacing/acceleration state into 264-byte buffer | Medium |
| FUN_180007b50 | Moves `count` 32-byte records src->dst, zeroes src count | High |

Fields: param4 supplies doubles at +0x30 (local_128) and others; driving behavior flag at +0x250; leading edge +0x270. Output param2: byte0=0, +8..+0x107 copied buffer, +0x110=local_10. First arg to 0x180043d80 is 0x66666666 (mode/int, not pointer) — UNPROVEN type. Translatable: no — needs driving behavior, vehicle type, network.

## 0x180042190

| Callee | Observed behavior | Confidence |
|---|---|---|
| FUN_1801d79d0 | Returns gradient/speed pair from edge (+CachedFunction lookup) | Medium |

Decompiled call shows 1 argument but callee signature takes 3 — UNPROVEN decompiler artifact (likely passes param2 and a delta). Uses global `*ZS` as divisor (UNPROVEN: scale factor). Fields: param2+0x270 double, param2+400 double. Translatable: no — needs edge/link types and global ZS.

## 0x180043cc0

| Callee | Observed behavior | Confidence |
|---|---|---|
| FUN_180043cf0 | Wrapper to 0x180043d80 with mode ~1.4, threshold 0.5 | Medium |

Thin unpacker: passes param3[0], param3[1] as edges plus param4. Translatable: no — same blockers.

## Overall

All five depend on unported C++ classes (CDrivingBehavior, CVehicleType, CNetwork, CLink, CachedFunctionWithYRangeImpl), the state iterator struct, vtable callbacks, and global ZS. Cannot translate standalone now. Nested callees additionally use FUN_180077d50, FUN_1800c6030, FUN_18003fd20, FUN_1801d78d0 (UNPROVEN relevance).