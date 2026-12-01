# Slot 14 (0x1800442a0) object layout — W74 acceleration builder

Source: `0x1800442a0.c` plus callees `0x180007b50`, `0x1801d8fe0`. `param_1` (behavior context) is **not dereferenced** in this function.

## CDrivingBehavior
No fields are accessed by slot 14.

| offset | width | r/w | inferred meaning | confidence |
|---|---|---|---|---|
| — | — | — | not used in 0x1800442a0 | PROVEN |

```rust
// No fields accessed by slot 14.
struct CDrivingBehavior {}
```

## Subject vehicle (`param_3`)

| offset | width | r/w | inferred meaning | confidence |
|---|---|---|---|---|
| 0xd8 | f64 | R | vehicle scalar; `== 0.0` selects the zero-result branch (recovered layout: route coord) | LIKELY |
| 0x180 | f64 | R | lower clamp for candidate acceleration (recovered layout: min acceleration) | LIKELY |
| 0x5dd | i8 | R | direction flag; passed to `0x1801d8fe0` and used for sign handling | LIKELY |

```rust
#[repr(C)]
struct SubjectVehicle {
    /* 0xd8 */ route_coord: f64,
    /* 0x180 */ min_acceleration: f64,
    /* 0x5dd */ direction_flag: i8,
}
```

## Other vehicle (`param_4`)

| offset | width | r/w | inferred meaning | confidence |
|---|---|---|---|---|
| 0x08 | i8 | R | vehicle type code (thresholds 0.1 if type==5 else 1.0; +0xd8 used if type-1<4 or type==6) | PROVEN |
| 0xd8 | f64 | R | other vehicle route coord (threshold in `0x1801d8fe0` and `local_258`) | LIKELY |
| 0xe0 | f64 | R | other vehicle speed; clamped to `<= 0` before the recovery term | LIKELY |

```rust
#[repr(C)]
struct OtherVehicle {
    /* 0x08 */ vehicle_type: i8,
    /* 0xd8 */ route_coord: f64,
    /* 0xe0 */ speed: f64,
}
```

## State array (`param_5: &[f64]`)

Indices 0,1,2,3,5 are read; 4 and 6 are not touched by slot 14 (caller slot 13 uses index 6).

| offset | width | r/w | inferred meaning | confidence |
|---|---|---|---|---|
| 0x00 (idx 0) | f64 | R | candidate base `dVar2` seed | UNPROVEN |
| 0x08 (idx 1) | f64 | R | relative-speed term `dVar3` | UNPROVEN |
| 0x10 (idx 2) | f64 | R | threshold `dVar9`; becomes `result[0]` when recovery flag is set | UNPROVEN |
| 0x18 (idx 3) | f64 | R | denominator/time headway; must be nonzero | LIKELY |
| 0x28 (idx 5) | f64 | R | correction term `(state[5]-state[0])*0.4/state[3]` | UNPROVEN |

```rust
// Minimum 6 doubles for slot 14; slot 13's caller may pass 7+.
type StateArray = [f64; 6];
```

## Result buffer (`param_2`, temporary candidate)

Zero branch writes a 0x20-byte record with count 1 and `result[0x23]=0`; nonzero branch writes:

| offset | width | r/w | inferred meaning | confidence |
|---|---|---|---|---|
| 0x00 | f64 | W | `dVar9`: state[2] or 0.0 depending on `0x1801d8fe0` flag | UNPROVEN |
| 0x08 | i8 | W | recovery/permission flag `cVar5` | LIKELY |
| 0x09 | i32 | W | packed field `local_25f` | UNPROVEN |
| 0x0d | i16 | W | packed field `local_25b` | UNPROVEN |
| 0x0f | i8 | W | packed field `local_259` | UNPROVEN |
| 0x10 | f64 | W | candidate accel `dVar2` (record payload) | LIKELY |
| 0x18 | f64 | W | `abs(dVar2)` | LIKELY |
| 0x20 | f64 | W | time term `local_238` (0 or max(0,(abs-dVar1)/dVar2)) | UNPROVEN |
| 0x28 | u32 | W | flag `uStack_230` (0 or 1) | UNPROVEN |
| 0x2c | u32 | W | `uStack_22c` (0) | PROVEN |
| 0x30 | i64 | W | `local_228` (0), only in 0x40-byte record | PROVEN |
| 0x38 | f64 | W | `abs(local_240)`, only in 0x40-byte record | LIKELY |
| 0x40 | i64 | W | `local_218` (-1.0 bits), only in 0x40-byte record | PROVEN |
| 0x48 | u32 | W | `local_210` (0), only in 0x40-byte record | PROVEN |
| 0x110 | f64/i64 | W | `dVar8` (overlaps the record count slot used by `0x180007b50`) | UNPROVEN |
| 0x118 | f64 | W | `dVar2` candidate acceleration (`result[0x23]`) | LIKELY |

```rust
#[repr(C)]
struct Slot14Result {
    accel_seed: f64,            // +0x00
    packed: u64,                // +0x08: i8/i32/i16/i8 packed
    record: [u8; 0x40],         // +0x10: 0x20 or 0x40 bytes
    count_or_dvar8: i64,        // +0x110
    accel: f64,                 // +0x118
}
```

## Remaining external dependencies

- Global `*ZS` (double) read in `dVar2 * *ZS + dVar1`; must be threaded or defined as global.
- Direct callee `0x1801d8fe0` (recovery/permission flag); simple and translatable alongside.
- Direct callee `0x180007b50` (record mover); trivially inlinable.
- Vehicle structs only need the three accessed fields; full VISSIM vehicle layout is not required.
- Record count semantics at `+0x110` and packed `+0x08` field meanings are not fully recovered.
- Caller slot 13 (`0x1800433a0`) consumes this result and maps it into the outer result buffer.

## Verdict

Translatable now: all control flow and arithmetic are recoverable; no network lookup, CNetwork, callback, or cached-distribution dependency exists in this function. The only externals are the global `*ZS` (thread as a parameter) and two trivial callees.