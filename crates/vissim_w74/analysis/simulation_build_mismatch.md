# Simulation.dll: installed 2025 build vs the decompiled 2027 build (W74 functions)

The installed `C:\Program Files\PTV Vision\PTV Vissim 2025\Exe\Simulation.dll` (6,679,552 B,
sha256 6B034B4A…) differs from `D:\ptv-re\bin\Simulation.dll` (7,210,496 B, sha256 E451254E…;
the VISSIM 2027 build that every `vissim_w74` port was taken from). This note compares, function
by function, the W74 code the crate ports. No Rust was changed.

## 1. Decompile of the installed build

- Tool: Ghidra 12.1.4 `analyzeHeadless`, default analyzers, post-script
  `D:\ptv-re\scripts\DecompileAllToDir.java`. The REA session route was not needed: plain headless
  auto-analysis finished in 168 s.
- Attempt 1 was killed (log `D:\ptv-re\_log\sim2025_headless_attempt1_killed.log`). Attempt 2
  completed (`_log\sim2025_headless.log`): `DONE written=14590 failed=1` (the one failure is
  `0x1801d2bb0`, not W74).
- Output: `D:\ptv-re\decomp\Simulation2025\functions\<addr>.c` plus `index.tsv` (addr, name, size,
  status). Project: `D:\ptv-re\ghidra_tmp\Sim2025.gpr`.
- Function count is 14,590, against 21,042 in the 2027 REA decompile. That gap comes from a
  different analysis profile as well as the different build. Every function used below exists in
  both builds.

## 2. How functions were paired (2027 → 2025)

1. Vtables from RTTI (`scripts/rtti_vtable.py`): `CWiedemann74InteractionModel` is at
   0x18046dce0 (2027) and 0x1803f8980 (2025), both with 15 slots, so slots pair 1:1.
2. Helpers: aligned call sites in the decompiled C of already-paired functions
   (`scripts/pair_calls.py`, new), then text similarity (`scripts/match_builds.py`) for the rest.
3. Lane-change functions are confirmed by name. The 2025 build still carries the full
   `critical_assert` strings (`C:\Build\Vision\VISSIM250\...\WinnerLaneChange.cpp`, function
   signatures). The 2027 build has only the lambdas.
4. Per pair, `scripts/compare_pairs.py` (new) writes normalized C and instruction diffs
   (RIP-relative doubles resolved to values) into `D:\ptv-re\decomp\Simulation2025_vs_2027\`.
   Every pair below was then read by hand.

The 2025 build keeps its double constants in `.rdata` globals (`DAT_180469d58` = 0.5, `…d40` = 0.4,
`…d08` = 0.1, `…dd8` = 1.4, `…d70` = 0.75, `…da8` = 1.0, `…ce8` = 0.01, `…e00` = 2.0, `…ed0` = 20.0,
`…dc0` = 1.1, `…e40` = 3.6, `…e70` = 5.0, `…ea8` = 10.0, `a070` = -2.0, `a060` = -1.0,
`a000`/`a0f0` = ±DBL_MAX; all read from the DLL). The 2027 build inlines them. No W74 function
pair uses a different constant value.

Layout changes that do NOT change behaviour (and inflate the textual diff everywhere):
- Vehicle fields shifted by +0x40/+0x50 in 2025 (speed 0xd8→0x128, accel 0xe0→0x130, z 0x260→0x2a0,
  vehType 0x208→0x250, …).
- The leader is reached through a wrapper (`param_3[1] + 0x18`) in 2025. In 2027 `Vordermann` is
  a tagged pointer.
- The `Vordermann` direction is `int @+0x38` in 2025 and `byte @+0x39` in 2027.
- FUN_180043990's 4-double output is written in reverse order in 2025, and slot 1 reverses it
  back, so the consumer layout is the same.
- Ghidra's 2025 output of slot 1 hides the `dv` store into `out[1]`. The disassembly
  (0x18002a3ef `movsd [rdi+8], xmm6`) shows it is the same as 2027.

## 3. Pair table

| Function (Rust home) | 2027 | 2025 | Verdict |
|---|---|---|---|
| ICarFollowingModel::Create (`lib.rs`) | 0x18003faa0 | 0x180026df0 | byte-identical after normalization |
| ApproximateGrossSafetyDistance, slot 3 (`lib.rs`) | 0x180042ef0 | 0x18002a540 | **differs (signature, FP order)**, §4.5 |
| GetW74axAddInternal (`lib.rs`) | 0x180043780 | 0x18002aee0 | identical |
| slot 1 state extract (`state_extract.rs`) | 0x180042d40 | 0x18002a2c0 | **differs**, §4.2 |
| slot 2 (`state_extract.rs`) | 0x180042e40 | 0x18002a470 | **differs**, §4.3 |
| slot 6 comfort setup (`comfort_gap.rs`) | 0x1800430a0 | 0x18002a6d0 | identical |
| slot 7 closing threshold (`closing_threshold.rs`) | 0x180042190 | 0x18002a7c0 | identical |
| slots 8, 9 (`thresholds.rs`) | 0x180042260 / 0x1800422b0 | 0x180029870 / 0x1800298c0 | identical |
| slot 10 (`thresholds.rs`) | 0x180043c60 | 0x18002b410 | identical |
| slot 11 (`action.rs`) | 0x1800432e0 | 0x18002a9e0 | identical |
| slot 12 (`comfort_gap.rs`) | 0x180043cc0 | 0x18002b470 | identical |
| slot 13 regime classifier (`slot13.rs`) | 0x1800433a0 | 0x18002aaa0 | identical (same thresholds, ties, enum) |
| slot 14 deceleration builder (`acceleration_builder.rs`) | 0x1800442a0 | 0x18002ba20 | identical |
| standstill gap (`gap_real::standstill_gap_distance`) | 0x1800437e0 | 0x18002af40 | identical |
| relative distance (`gap_real::relative_distance`) | 0x18003fc60 | inlined in slot 1 | **differs**, §4.2 |
| gap filler "fill_four" (`gap_real::fill_four`) | 0x180043990 | 0x18002b110 | same maths, but calls the differing factor callback |
| safety-distance factor (`cached_lookup::safety_dist_factor`) | 0x180042530 | 0x180029b00 | **differs**, §4.1 |
| lateral-gap reduction (`cached_lookup::lateral_gap_reduction`) | 0x18003fd20 | 0x1800271e0 | identical |
| per-class bx lookup (`cached_lookup::map_find`) | 0x180077d50 (hash map) | inlined `std::map` walk | identical result |
| state filler (`state_fill.rs`) | 0x180043190 | 0x18002a8a0 | identical |
| acceleration candidates (`acceleration_candidates.rs`) | 0x1800445b0 | 0x18002bd90 | identical |
| comfort-gap builder / unpacker | 0x180043d80 / 0x180043cf0 | 0x18002b530 / 0x18002b4a0 | identical |
| edge/gradient lookup | 0x1801d79d0 | 0x1801947f0 | identical |
| recovery/permission flag | 0x1801d8fe0 | 0x180195f60 | identical |
| WunschSpwRichtung (`lane_change.rs`) | 0x1801db2a0 | 0x180198220 | no constant differences, same callees; heavy inlining, not proven line by line |
| helpers 0x1801d1f00 / 0x1801daff0 | | 0x18018bcc0 / 0x180197fa0 | same callees; not proven line by line |
| RearAdjacentVehicleReaches… (`lane_change.rs`) | 0x1801ab9f0 | 0x180165b30 (named) | same arithmetic; distance helpers refactored, §4.6 |
| DoesFrontVehicleAllowLaneChange (`lane_change_gap.rs`) | 0x1801ab550 | 0x1801656d0 + 0x180165500 (named) | **differs**, §4.4 |
| FzWechseltSpur gap check (`lane_change_gap.rs`) | 0x1801abd00 | 0x180165eb0 (named) | same arithmetic; rear-distance helper differs, §4.6 |
| ShouldCancelBecauseOfVehiclesFrom2ndNextLane | 0x1801ac270 | 0x180166450 (named) | same |
| MustCancelOngoingLaneChange_WinnerALCModel | 0x1801ac3b0 | 0x1801665a0 (named) | same, except the dir == 0 path, §4.7 |

## 4. Differences, ranked by effect on simulated speed

### 4.1 Safety-distance factor: cut-in recovery ramp exists only in 2027 (rank 1)
`FUN_180042530` (2027) scales the comfort part of the desired gap (`fill_four` multiplies by it).
Both builds take `min(1, value_7)`, then the `+0xd0` cap, then `GetActiveSafetyDistFactorLaneChg`.
2027 adds a second stage:
- It loops over records on the own vehicle (`+0xaa0..+0xaa8`, stride 0x18) whose id matches the
  leader.
- For each match: `min(1, factorLaneChg(leader lane) + 0.1·(SimZeit − t_record))`.
- The final factor is the minimum of the first stage and that ramp.

The 2025 function (169 B against 415 B) stops after the first stage. It has no records, no
`SimZeit`, and no second `GetDrivingBehaviorForVehicleType`. So in 2027, a vehicle that was just
cut in on keeps a smaller desired gap for up to (1 − f)/0.1 s (4 s for f = 0.6) and brakes less.
The 2025 build brakes to the full gap at once. This affects weaving, merges and dense multi-lane
links.
- **Rust follows 2027** (`cached_lookup::safety_dist_factor`, `records` loop, test
  `factor_with_records`).
- Live effect today: none. `state_real` defaults `factor_callback` to `|_, _| 1.0`, so neither
  build's factor reaches the live path.
- To match the installed VISSIM, drop the records stage when this is wired in.

### 4.2 Slot 1: lateral-overlap distance scaling exists only in 2027 (rank 2)
In 2027 the slot-1 gap is `FUN_18003fc60`:
- Base: `|Δx| = |x_lead − x_own − off|`.
- If own `+0x6c0` is set and the leader is a vehicle (type 1..6 or 11), it subtracts the lengths
  and returns `(own[+0x6b8] − 1)·excess + |Δx|`.

The 2025 slot 1 inlines plain `|Δx|` (or the behaviour default `+0xa8` without a leader). It has
no `+0x6c0`/`+0x6b8` logic. Slot 1 is otherwise the same: the safety-factor call goes through
4.1, and the `out[6] = |v| − |v_ref|` field is unchanged.
- **Rust follows 2027** (`gap_real::relative_distance`, `flag_6c0`, `field_6b8`).
- Live effect: none. `mapping.rs` pins `flag_6c0 = 0`, which gives the 2025 result.

### 4.3 Slot 2: dv sign flip for the own-vehicle flag +0x5dd (rank 3)
In the 2025 slot 2 (0x18002a470), `dv = v_own − v_lead` is negated when the own vehicle's
reverse/opposite-lane flag (`+0x5d5`, = 2027 `+0x5dd`) is set. The 2027 slot 2 does not negate,
although the 2027 slot 1 does. Rust `extract_state_2` does not negate, so it **follows 2027**.
This only matters for vehicles with that flag set (opposite-direction overtaking), which none of
our scenarios have.

### 4.4 DoesFrontVehicleAllowLaneChange (rank 4, lane-change timing only)
- 2027 adds a global early-out at the top: `CGlobalSimulationData+0x140` set-membership test
  `FUN_18000b500` returns 0, which refuses the change.
- The route-end flag passed to `FUN_1801dc040`: 2025 calls `TEchtesFahrzeug::IsOnRoute(pos, true)`.
  2027 checks the last element of the extended link sequence inline (and a `+0xac0` list).
- 2027 handles `Vordermann` direction 1 (behind) in the closing-rate tail. 2025 assumes the forward
  form.
- The slow-front-vehicle block (`gross < 5·len`, `v_front < 5`, `≥ 20 s`, same lane) and the
  closing-rate test `(|v_est| − |v_front|)/(gap − safe) < 1/beh[+0x418]` are the same in both
  builds. 2025 evaluates the `20 s` test before `gross < 5·len`, but they are side-effect-free ANDs.
- **Rust ports only the two shared inner checks**, which match both builds. Neither build's
  early-out is ported, so for that part Rust follows **neither**.

### 4.5 ApproximateGrossSafetyDistance: signature and summation order (rank 5, ≤ 1 ulp)
- 2025: `double f(z, v, len, vehType)` returns `max(0, √max(v,0.1)·(bxMult·z + bxAdd)) +
  max(0, 2z + ax − 1) + len`.
- 2027: returns a `SafetyDistances` struct through a hidden pointer, with an extra trailing
  `scale` (every caller found passes 1.0). It sums `(min + len) + comfort`.
- Same formula. The only numeric difference is the association order, at most 1 ulp.
- **Rust follows 2027** (`max = min_gap + comfort`).

**Not a build difference, but settled by the 2025 decompile.** The 2025 signature has no hidden
pointer, so its arguments are unambiguous. Callers `FUN_180027160` (2025) and `FUN_1801ab330`
(2027) both pass `(z, speed, length, type)`: z is `+0x2a0`/`+0x260` (or 0.5), then speed.

The "unused leading double" in the 2027 decompile is the struct return pointer. In
`lib.rs::approximate_gross_safety_distance(speed, vfactor, …)` the first argument is therefore
**z**, not speed, and `vfactor` is **speed**. `get_w74_ax_add_internal`'s argument is z too.

`MSCFModel_Wiedemann::vissim_secure_gap` calls it as `(speed, 1.0, len, …)`. That computes
`2v + ax − 1 + (bxMult·v + bxAdd)` instead of `ax + 2z − 1 + (bxAdd + bxMult·z)·√v`. Example with
ax 2, bxAdd 2, bxMult 3, z 0.5 and v = 13.9 m/s: 72.5 m from the current call against 15.1 m from
the correct one.

This is the largest behavioural error found in the comparison. It inflates
`get_secure_gap` (insertion and lane-change safety) whenever `vissimW74` is on. It is in
**neither** build: it is a caller bug in the Rust code. It does not touch the longitudinal slots,
which compute the comfort term directly with `√|v|`.

### 4.6 Rear-distance helpers in the gap check (no speed effect expected)
- 2027 `FUN_1801aaa30` subtracts the own length when the `Vordermann` byte `+0x38 == 1`.
- 2025 (inlined in 0x180165eb0, and `FUN_180164bb0`) subtracts it unconditionally (0x165eb0) or
  when the own `+0x5d5` flag is set (0x164bb0).
- The two are equivalent if that `Vordermann` byte mirrors those flags. That is plausible but
  UNPROVEN.
- The CACC standstill helpers (2027 0x18003ff60 vs 2025 0x1800274e0) are identical.

### 4.7 MustCancelOngoingLaneChange with direction 0 (no effect)
2027 asserts (`FUN_1801ac810`). 2025 returns an uninitialised register. Unreachable in valid
states.

## 5. Bottom line
- **Longitudinal W74 is the same in both builds.** That covers slots 1–14 maths, the standstill
  gap, the comfort gap, the thresholds, the state filler, the acceleration candidates and the
  safety distance formula.
- The only 2027-only behaviour that touches car-following speed is the cut-in recovery ramp in
  the safety-distance factor (4.1), plus the dormant lateral-overlap branch (4.2). The Rust port
  carries both, but the live path disables both today.
- So "the W74 port came from the wrong build" does not by itself explain speed mismatches against
  VISSIM 2025.
- The 2025 decompile does settle an argument-order question: `vissim_secure_gap` feeds speed
  where VISSIM expects z (4.5).
- Lane-change code is heavily refactored between builds (inlining, tagged pointers, a new global
  early-out). Its arithmetic matches wherever it was compared. `WunschSpwRichtung` and its two
  helpers were checked only for constants and callees, not line by line.
