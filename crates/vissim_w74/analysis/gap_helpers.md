# W74 gap helpers (decompiled analysis)

Scope: read-only analysis of three VISSIM 2027 helpers used by W74 state methods.
Classification per function: A = pure arithmetic over numeric inputs; B = dependent on
network/edge/vehicle objects or unresolved globals. UNPROVEN marks guesses.

## 0x180043990 (FUN_180043990) — B

Signature: `double* (param_1, out: double*, param_3: double, param_4: double, param_5: longlong*)`.
Fills `out[0..4]` (base distance, gap, factor, total). Depends on driving behavior, two edges,
a state struct with vtable callbacks, and a map lookup.

Callees:
- FUN_180077d50 (map lookup: `*(param_1+8)+0x488 + 0xa8`, local 128-byte buffer, &vehicle-type ptr) — UNPROVEN map type.
- FUN_180042530 (`*(param_1+8)`, param_5) — UNPROVEN.
- CDrivingBehavior::IsRecoverySlowActive (`*(param_1+8)`).
- CDrivingBehavior::IsEnforceAbsoluteBrakingDistanceActive (`*(param_1+8)`).
- ABS, sqrt/SQRT (math).

Field offsets read:
- param_1: +8 driving behavior ptr.
- driving behavior (lVar8): +0x40 double, +0x48 double, +0x250 char flag, +0x268 double, +0x488 ptr (+0xa8 map).
- param_5 state struct: [0] leading edge ptr, [1] trailing edge ptr, [2] double, [3] byte flag, [4] fn ptr, [5] fn ptr, [6] context, [8] byte flag.
- trailing edge (lVar2): +8 char type, +9 char, +0x18 ptr (+0x40 double), +0x5dd char, +0x208 vehicle-type ptr.
- leading edge (lVar3): +0x18 ptr (+0x40 double), +0x5dd char, +0x260 double, +0x4f8 double, +0x6a8 double, +0x48 double, +0x188 double.
- map hit (plVar7[1]+8): +0x20 double, +0x8 double (overrides uVar11/uVar13).

Globals: none explicit (UNPROVEN: global constants 0.1, 0.0 used as literals).

Missing types: CDrivingBehavior, edge/link type, vehicle-type type, state iterator struct with
vtable callbacks, map container (FUN_180077d50 result), and FUN_180042530.

## 0x1800437e0 (FUN_1800437e0) — B

Signature: `double (param_1, param_2, param_3)`. Standstill/gap distance from driving behavior
with vehicle-type branch.

Callees:
- CDrivingBehavior::TryGetVehClassFollowingBehaviorForVehicleTypeOrDefault (this, `*(param_3+0x208)`).
- CDrivingBehavior::IsStandstillDistanceIsFixActive (this).
- FUN_18003fd20 (param_2, param_3, `*(param_1+8)`) — subtracts result at end.

Field offsets read:
- param_1: +8 CDrivingBehavior* (this).
- driving behavior: +0x38 double, +0x250 char flag (CVar1), +0x210 double.
- param_2 (edge/vehicle): +0x5dd char, +0x9a8 char, +0x260 double.
- param_3 (vehicle type/edge): +8 char type, +9 char, +0x208 vehicle-type ptr (or null).
- CVehClassFollowingBehavior (pCVar4): +0x18 double.

Globals: none explicit. UNPROVEN: bit table `0x841U` used for char+9 classification.

Missing types: CDrivingBehavior, CVehClassFollowingBehavior, edge/vehicle type, FUN_18003fd20.

## 0x18003fc60 (FUN_18003fc60) — B

Signature: `double (param_1: longlong*, param_2)`. Abs relative distance between two edges
minus offsets.

Callees: none except ABS.

Field offsets read:
- param_1 state struct: [0] leading edge ptr (lVar2), [1] trailing edge ptr (lVar1), [2] double,
  [3] byte flag, [9] double.
- param_2: +0xa8 double (returned when param_1[1]==0).
- trailing edge (lVar1): +0x10 double, +0x18 ptr (+0x40 double), +8 char type.
- leading edge (lVar2): +0x10 double, +0x18 ptr (+0x40 double), +0x5dd char, +0x6b8 double,
  +0x6c0 char flag.

Globals: none explicit.

Missing types: edge/link type, state iterator struct (param_1).

## Summary

All three are B: they dereference edge/vehicle/driving-behavior/state-iterator objects and call
unported methods. None implemented in gap.rs. UNPROVEN: all field-type and callee-identity guesses
above (Ghidra decompiler output, not original source).
