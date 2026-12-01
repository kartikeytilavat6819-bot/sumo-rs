# VISSIM 2027 W74 vtable slots 13/14 — acceleration analysis

Source: decompiled `Simulation.dll` (not original source). Addresses are image-base relative.

## 0x1800433a0 — slot 13 "complex step/result builder"

Signature: `double* f(behavior_ctx*, result*, vehicle_ctx*, double* state, cb)`.

Facts:
- `param_1+8` is a `CDrivingBehavior*` (used for `GetNetwork`, flags at +0x250, +0xa8, +0x260, +0x298).
- `param_3` is a vehicle-pair context: `*param_3` = subject vehicle, `param_3[1]` = other; `param_3+4` is a function-pointer table used by `FUN_180043190`.
- `param_4` is a 7+ double state array (indices 0,1,5,6 used).
- `param_2` is a mixed result buffer: byte state code at +0x20; doubles at 0,8,16,24; a copied 0x20-byte record list at +0x78 with count at +0x100; doubles at +0x178,+0x180,+0x188; bytes at +0x68,+0x70,+0x188,+0x1c8.
- Computes a state code `cVar7` in {0..4} from gap/speed comparisons; throws `std::runtime_error("invalid enum value")` otherwise.
- Dispatches to one of four builders:
  - 0/1: `FUN_180043cf0` then copies result; state code 0.
  - 2: inline comfort-distance calc; state code 2.
  - 3: `FUN_1800445b0`; state code 4.
  - 4: `FUN_1800442a0`; state code 3.

Direct callees:

| Callee | Observed behavior | Confidence |
|---|---|---|
| 0x180043190 | Fills 6 doubles (param_2) from vehicle speed, behavior flag, and state; uses a vtable call through param_4 | High |
| 0x180043cf0 | Computes comfort gap `local_18` (0.4×per-vehicle or 0.2) with +0.5+0.1×speed term when speed≥1.4, then calls 0x180043d80 | High |
| 0x18000bb30 | Moves/copies 0x20-byte records (count at +0x100) from src to dst, updating counts | High |
| 0x1801d79d0 | Returns desired-speed pair from cached distributions + gradient; reads vehicle +0xd8/+0xe0/+0x1f0/+0x1f8/+0x208/+0x9e0/+0x9f0 | High |
| 0x1800445b0 | Builds an acceleration candidate list; reads vehicle +0xd8/+0x180 and other-vehicle type; uses network attr lookup and callback param_6 | Medium |
| 0x180003df0 | Constructs `std::runtime_error` with given message (here "invalid enum value") | High |
| 0x1800442a0 | Slot 14 acceleration/result builder (see below) | High |

Guesses (UNPROVEN): exact semantic names of state codes 0–4; meaning of param_4 indices; meaning of behavior +0xa8 threshold; whether param_5 callback returns speed or acceleration.

## 0x1800442a0 — slot 14 "acceleration/result builder"

Signature: `double* f(ctx, result*, vehicle, other_vehicle, double* state)`.

Facts:
- If `vehicle+0xd8 == 0.0`: writes a zeroed 0x20-byte record (count 1) and `result[0x23]=0`; returns.
- Otherwise computes a candidate acceleration `dVar2` from state indices 0/2/3/5 and vehicle speed/gradient, clamped to vehicle+0x180 and 0.
- Reads `*ZS` (global double) in `dVar2 * *ZS + dVar1` and `-pdVar6[6] / *ZS`.
- Uses vehicle type byte at +8 and direction flag at +0x5dd; other-vehicle type at +8 and speed at +0xd8/+0xe0.
- Recovery mode: if `vehicle+0x4f8 <= vehicle+0x6a8` (and unequal) and `IsRecoverySlowActive`, multiplies result by behavior+0x260.
- Writes result: byte at +8 (cVar5), int at +9, short at +13, byte at +15, double at 0, +0x110, and a record list at +16 (0x20 or 0x40 bytes) with count at +0x100, plus `result[0x23]=dVar2`.
- Calls `FUN_1801d8fe0(vehicle+0x5dd, other_vehicle)` for a boolean recovery/permission flag.

Direct callees:

| Callee | Observed behavior | Confidence |
|---|---|---|
| 0x180007b50 | Memmoves 0x20-byte records (count at +0x100) from src to dst and clears src count | High |
| 0x1801d8fe0 | Returns bool from vehicle/other-vehicle type and speed signs (threshold dVar4 = 0.1 if type==5 else 1.0) | Medium |

Guesses (UNPROVEN): `*ZS` global meaning; exact semantic of cVar5; whether dVar8 tiny-subnormal values are flags; full vehicle struct layout beyond observed offsets.

## Translatability

Control flow and arithmetic are recoverable from decompilation. **Not translatable to a faithful standalone Rust function today**: depends on unported C++ object graphs (CDrivingBehavior, vehicle, CNetwork/INetworkSimDataHandler, cached speed distributions, global `*ZS`, callback) and on exact packed result-struct layout. Missing pieces: vehicle state field definitions, behavior fields (+0xa8,+0x250,+0x260,+0x298), network attribute lookup, cached-function objects, and the callback contract. A partial port would require defining these types first. No Rust code changed.