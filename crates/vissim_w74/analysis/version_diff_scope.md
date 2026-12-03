# Simulation.dll 2025 vs 2027: which ported functions changed

This scopes how far the `vissim_w74` port, which was translated from the 2027 decompile
(`D:\ptv-re\decomp\Simulation\functions`), differs from the installed VISSIM 2025 SP11
(`C:\Program Files\PTV Vision\PTV Vissim 2025\Exe\Simulation.dll`, sha256 6b034b4a…; decompile
`D:\ptv-re\decomp\Simulation2025\functions`, 14,590 functions). No Rust was changed. This
extends `simulation_build_mismatch.md`, which covered only the W74 longitudinal slots.

## 1. Scope and method

**Function list.** I took every `0x18…` / `FUN_18…` / `DAT_18…` token in `src/*.rs`, `src/bin/*.rs` and
`README.md` (HEAD plus the uncommitted working tree), and resolved each against the original 2027
`decompile-index.json`.

- **106 Simulation.dll functions are in scope.** That is 104 2027 entry points, plus
  `CVehicleLaneInfoConcretizer::Concretize` (2027 0x180189990) and `SetRandomNumberGenerator`
  (2027 0x1801198c0). Those two were added by the uncommitted `lane_change.rs` / `rng.rs`, which
  cite their 2025 addresses 0x1801453b0 / 0x1800ea330.
- **0x180262b90 is cited only in HEAD `rng.rs`.** The uncommitted `rng.rs` drops it. It is listed
  anyway.

**Out of scope (other DLLs or data):**
- `pedestrian*.rs` addresses (PedestrianModel.dll).
- `rbc_*.rs` addresses (RBCController.dll).
- `lane_change_gap.rs` 0x180abb930…0x180abc5d0 (Network.dll `CDrivingBehaviorBase::Set*`).
- `lane_change.rs` Op.dll addresses (0x180041b70, 0x180041fd0, 0x180042b20, 0x180056bb0/be0/d30).
- `rng.rs` MathBase/Utilities addresses.
- Data addresses 0x180482b50 and 0x180623078.
- Interior addresses such as `insertion.rs` 0x180056116 / 0x180111700, which were mapped to the
  functions that contain them.

**Pairing (2027 → 2025):**
- Recovered names (2025 keeps unqualified names and full `critical_assert` signatures).
- `D:\ptv-re\scripts\pair_calls.py`, call-site propagation from the vtable-paired W74 slots.
- `match_builds.py` text similarity.
- Unique strings: the matrix-range messages gave 0x1800e2e80, and "Meso-Simulation initialisieren"
  gave 0x180219980.
- Every pair was then diffed with `compare_pairs.py`, with normalised C and asm and RIP doubles
  resolved. Scratch output is in `%TEMP%\vds76\diffs`, outside the repo.

**Reading the diffs.**
- Each non-trivial diff was read by hand.
- The W74 longitudinal verdicts reuse `simulation_build_mismatch.md` §3–4. I re-checked them against
  the new diffs, and checked 0x1800c6030 myself.
- Layout-only differences are not counted as changes:
  - Vehicle fields +0x40/+0x50.
  - `.rdata` constants in 2025 against inlined ones in 2027. Every `DAT_` value used was read from the PE.
  - Leader wrapper against tagged pointer.
  - 2027 assert lambdas against inline `PostAssert` in 2025.
  - Inlining and outlining.

**Data hazard.** During this session `D:\ptv-re\decomp\Simulation\decompile-index.json` was
overwritten with a **2025** index (`target_sha256` 6b034b4a…, unprefixed addresses). The 2027 `.c`
files are intact (dated 2026-10-29). All lookups here used the original 2027 index, which was read
before the overwrite. For 2027 names, use the `// name:` header in each `.c` file.

## 2. Counts

| verdict | count |
|---|---|
| unchanged (same behaviour; layout, constants or inlining only) | **74** |
| changed (behaviour or FP differs) | **17** |
| missing in 2025 as a standalone function | **15** (10 assert lambdas or inlined helpers with the same logic; 0x180077d50, 0x1801aada0, 0x18017bc60 and 0x1801d5780 inlined with the same result; 0x180119c30 inlined with only the forward-gap case) |

Of the 17 changed functions, the Rust port follows **2027** in 7, **2025** in 1 and **neither** in 3;
the other 6 are only referenced, not ported. The changes inside ported code are all either dormant on the
live path or pinned to the 2025 result.

## 3. Function table

**Legend**
- U = unchanged, C = changed, M = missing in 2025.
- Rust follows: "both" means the builds agree and the port matches them. "ref" means the function is
  only referenced or its effect is a caller input.

### 3.1 W74 car-following (longitudinal)

| function (Rust) | 2027 | 2025 | verdict | what changed | Rust follows |
|---|---|---|---|---|---|
| ICarFollowingModel::Create (`lib.rs`) | 0x18003faa0 | 0x180026df0 | U | byte-identical | both |
| relative distance (`gap_real`) | 0x18003fc60 | inlined in 0x18002a2c0 | C/M | 2025 is plain `abs(dx)`; 2027 adds the lateral-overlap `(+0x6b8 − 1)·excess` term when `+0x6c0` is set | 2027 (pinned `flag_6c0 = 0`, which gives the 2025 result) |
| lateral-gap reduction (`cached_lookup`) | 0x18003fd20 | 0x1800271e0 | U | layout | both |
| slot 7 closing threshold | 0x180042190 | 0x18002a7c0 | U | constants become `DAT_` | both |
| slot 8 / 9 thresholds | 0x180042260 / 0x1800422b0 | 0x180029870 / 0x1800298c0 | U | — | both |
| safety-distance factor (`cached_lookup::safety_dist_factor`) | 0x180042530 | 0x180029b00 | **C** | the 2027 cut-in recovery ramp `min(1, f_lc + 0.1·(t − t_rec))` over the `+0xaa0` records is absent in 2025 (169 B against 415 B) | 2027 (dormant: `factor_callback` = 1.0) |
| slot 1 state extract | 0x180042d40 | 0x18002a2c0 | **C** | relative distance inlined without the overlap term (above) | 2027 (pinned to the 2025 result) |
| slot 2 state extract | 0x180042e40 | 0x18002a470 | **C** | 2025 negates dv when own flag `+0x5d5` (2027 `+0x5dd`) is set | 2027 |
| slot 3 ApproximateGrossSafetyDistance (`lib.rs`) | 0x180042ef0 | 0x18002a540 | **C** | struct return dropped; summation order differs (≤ 1 ulp) | 2027 (see §5 on the caller bug) |
| slot 6 / 10 / 11 / 12 | 0x1800430a0 / 0x180043c60 / 0x1800432e0 / 0x180043cc0 | 0x18002a6d0 / 0x18002b410 / 0x18002a9e0 / 0x18002b470 | U | — | both |
| state filler (`state_fill`) | 0x180043190 | 0x18002a8a0 | U | layout | both |
| slot 13 regime classifier | 0x1800433a0 | 0x18002aaa0 | U | same thresholds, ties and enum | both |
| GetW74axAddInternal | 0x180043780 | 0x18002aee0 | U | — | both |
| standstill gap (`gap_real`) | 0x1800437e0 | 0x18002af40 | U | layout | both |
| fill_four (`gap_real`) | 0x180043990 | 0x18002b110 | U | same maths; output reversed and re-reversed by slot 1; calls the changed factor | both |
| comfort-gap unpack / build | 0x180043cf0 / 0x180043d80 | 0x18002b4a0 / 0x18002b530 | U | — | both |
| slot 14 deceleration builder | 0x1800442a0 | 0x18002ba20 | U | — | both |
| acceleration candidates | 0x1800445b0 | 0x18002bd90 | U | — | both |
| comfort-gap helper (`comfort_gap`) | 0x180007b50 | 0x180027100 | U | identical | both |
| AdaptTrajectoryToStopAtTheLatestAtTheGivenDistance | 0x1800c6030 | 0x1800aa840 | U | the evaluator callee now takes (vehicle, MessageContext) instead of speed; same phases and constants (3.0, 0.5, 0.001, 0.1) | ref (`shortcut:` in `comfort_gap_real.rs`) |
| per-class bx lookup (`cached_lookup::map_find`) | 0x180077d50 | inlined `std::map` walk in 0x18002b110 | M | absl hash map against std::map; same key, value and fallback | both (result) |
| edge/gradient lookup | 0x1801d79d0 | 0x1801947f0 | U | — | both |
| recovery/permission flag | 0x1801d8fe0 | 0x180195f60 | U | — | both |

### 3.2 Conflict areas (`conflict_gap.rs`, `conflict_handlers.rs`, `sumo_adapters.rs`)

| function | 2027 | 2025 | verdict | what changed | Rust follows |
|---|---|---|---|---|---|
| HandleCrossingWithRightOfWay | 0x180048d40 | 0x180030650 | U | inverted condition with swapped blocks, same result | both |
| message builder | 0x1800156c0 | 0x180008c80 | U | — | ref |
| merging stop test | 0x18004a040 | 0x180031950 | **C** | 2025 inlines the "can stop" test without 2027's `v ≤ 0 → can stop` guard (`FUN_180119720`), so a stopped vehicle with dist ≤ 0 is released (returns 1) | ref (`merging_yield`) |
| merging right of way | 0x18004a880 | 0x180032220 | U | the size gap is chunking | ref |
| CheckConflictAreaGap | 0x18004aea0 | 0x1800328a0 | U | assert inline | both |
| branching | 0x18004afd0 | 0x1800329d0 | U | — | both |
| merging classify/dispatch | 0x18004b0c0 | 0x180032ab0 | U | — | both |
| diagnostics ×3 | 0x18004b550 / 0x18004c0f0 / 0x18004ce60 | 0x180032fb0 / 0x180033a90 / 0x1800348e0 | U | text only | ref |
| crossing state-5 case | 0x18004d370 | 0x180034e70 | **C** | same missing `v ≤ 0` guard (kind 5 instead of 3) | ref (`crossing_state5_case0`) |
| crossing state-5 switch | 0x18004d630 | 0x1800351b0 | U | layout | both |
| HandleCrossing | 0x18004d910 | 0x1800354a0 | U | layout | both |
| crossing state | 0x18004db20 / 0x18004dc90 | 0x1800356d0 / 0x180035850 | U | layout | ref |
| state-5 kind | 0x18004dee0 | 0x180035aa0 | **C** | missing `v ≤ 0` guard, twice; leader length read differs (`*(*(p+0x18)+0x40)` against `p+0x88`, equivalence UNPROVEN) | ref (`state5_kind` input) |
| `veh %d` text | 0x180055190 | 0x18003cde0 | U | — | ref |
| assert lambdas | 0x1801064a0, 0x180106550 | inline | M | — | n/a |

### 3.3 Lane change (`lane_change.rs`, `lane_change_gap.rs`)

| function | 2027 | 2025 | verdict | what changed | Rust follows |
|---|---|---|---|---|---|
| bad-variant thrower | 0x180061ff0 | 0x18004a260 | U | — | ref |
| CPath remove (Rust's citation is a Network.dll address) | 0x180098690 | 0x18007d5d0 | U | — | n/a |
| signed gap wrapper | 0x180119c30 | inlined in 0x180165b30 / 0x1801656d0 | M/C | 2025 has only the forward gap; 2027 also handles a rear Vordermann (`+0x39 == 1`) | 2027 (superset) |
| Concretize | 0x180189990 | 0x1801453b0 | **C** | fixed-value path: 2027 calls Op.dll `ComputeFixedLaneChangePosition()`, 2025 copies `dist+8`; 2027 also stores an extra double | **2025** |
| own-length distance helpers | 0x1801aaa30 / 0x1801ab0c0 / 0x1801ab1c0 | 0x180164bb0 / 0x180165230 / 0x180165370 | **C** (refactor) | own length subtracted on Vordermann byte `+0x38 == 1` (2027), against unconditionally or on own `+0x5d5` (2025); equivalence UNPROVEN | ref |
| GetFirstRelevantVehicle | 0x1801aacc0 | 0x180164e30 | U | type 0x10 against 0x0e looks like an enum renumbering (UNPROVEN) | ref |
| CACC cast + standstill | 0x1801aada0 | inlined in 0x180165b30 | M | same | ref |
| gap helper | 0x1801aaee0 | 0x180165000 | U | 2025 adds a null guard | ref |
| DoesFrontVehicleAllowLaneChange | 0x1801ab550 | 0x1801656d0 + 0x180165500 | **C** | 2027 adds an early-out (`CGlobalSimulationData+0x140` set membership refuses the change); route-end flag via `IsOnRoute` in 2025 | neither (only the shared inner checks are ported) |
| parking-lot test | 0x1801d5620 | 0x1801924e0 (corrects the earlier note's 0x180165500) | U | `GetType()==1` against `GetDestinationType()==0x28aa` | ref |
| RearAdjacentVehicleReaches… / FzWechseltSpur gap / ShouldCancel… | 0x1801ab9f0 / 0x1801abd00 / 0x1801ac270 | 0x180165b30 / 0x180165eb0 / 0x180166450 | U | same arithmetic | 2027 |
| MustCancelOngoingLaneChange | 0x1801ac3b0 | 0x1801665a0 | U | **corrects earlier §4.7:** 2025 also asserts on dir == 0 | 2027 |
| width / lane width | 0x1801ac1f0 | 0x1801663d0 | U | — | ref |
| out-flags / finalize direction | 0x1801d1f00 / 0x1801daff0 | 0x18018bcc0 / 0x180197fa0 | U | 2027 adds a `HasLane` guard that every caller satisfies | 2027 |
| helper | 0x1801d5800 | 0x180192620 | U | branches reordered | ref |
| behaviour/direction test | 0x1801d5780 | inlined in 0x1801665a0 | M | same | ref |
| WunschSpwRichtung | 0x1801db2a0 | 0x180198220 | **C** (one test) | dwelling exit: `IsDwellingElement()` (2027) against `IsPTLineStop(dest) ∥ dest==0x28aa` (2025); rest same (20 steps / 200 m / 0.1 carry, ties); structure checked, not instruction by instruction | 2027 (`dwelling` input) |
| AktSpurInfo step | 0x180211380 | 0x1801c8d70 | U | extra unused double in 2027 | 2025 layout |
| min helper | 0x1803ef8d0 | 0x1803a53e0 | U | pointer against value | ref |
| platoon reserve + tail | 0x180387760 / 0x180387b90 / 0x180387bf0 | 0x1803442d0 / 0x180344770 / 0x1803447f0 | U | — | both |
| assert lambdas | 0x1801aa970, 0x1801ab2f0, 0x1801ab310, 0x1801abca0, 0x1801ac1b0, 0x1801ac390, 0x1801ac810 | inline (2025 line numbers +2 / +6) | M | — | n/a |

### 3.4 Inputs, priority rules, signals, platoons, RNG

| function | 2027 | 2025 | verdict | what changed | Rust follows |
|---|---|---|---|---|---|
| getParkingLotTIVolume | 0x180055830 | 0x18003d710 | U | — | ref |
| createVehicleInputs | 0x1800559c0 | 0x18003d8a0 | **C** (FP) | volume `A*(D*R)` (2025) against `(A*R)*D` (2027), 1 ulp | 2027 order |
| createVehicleInputs assert | 0x180056600 | inline | M | — | n/a |
| interval map lookup | 0x18005d220 | 0x1800449b0 | U | — | ref |
| matrix time-range check | 0x1801114b0 | 0x1800e2e80 | U | — | neither (partial port: missing the "beginnt vor" branch and the flag gate; messages only) |
| input section filter | 0x18017bc60 / 0x18017c2e0 | inlined in 0x180139d40 / 0x18013a320 | M / U | same | ref |
| input warnings | 0x180188fb0 / 0x1801890e0 | 0x180144ee0 / 0x180144fd0 | U | — | not ported |
| priority helpers | 0x1800f7f50 / 0x18016f2c0 / 0x18003b4b0 | 0x1800d0f90 / 0x18012e050 / 0x180022230 | U | — | ref |
| HandlePriorityTree | 0x180172de0 | 0x1801321c0 | U | extra `TaskSpecificData*`, null check | both |
| priority leaf gap search | 0x180173050 | 0x1801326c0 | **C** | 2025 `LookUpVehsOnPrioLeaf`(+`Backwards`), see §4 item 1 | neither (injected `eval`) |
| two-stage controller (×3), SetCurrentState | 0x1803b20b0 / 0x1803b23c0 / 0x1803b24e0 / 0x1803c4a80 | 0x18036e790 / 0x18036eaa0 / 0x18036ebd0 / 0x18037d8e0 | U | — | both |
| SchalteAlleSignalgeber | 0x1803d0370 | 0x180388d10 | **C** | 2025 runs block signals inline in the head loop (old algorithm, loop-order dependent); 2027 uses `CBlockSignalUpdateVisitor` after all heads, plus a secondary-head mode at `+0x14c` | neither (only the stop-sign loop is ported) |
| platoon follower / last vehicle / join / approach | 0x180385db0 / 0x180386360 / 0x180387290 / 0x1803872b0 | 0x1803426d0 / 0x180342c80 / 0x180343da0 / 0x180343dc0 | U | 2025-only constants −1.0, 0.001, 2.0 are `DAT_`s with the same values | both |
| meso RNG seeding | 0x180262b90 | 0x180219980 | U | meso-only mt19937_64 seeding, not the micro RNG | n/a (HEAD cited it; the uncommitted rng.rs dropped it, correctly) |
| SetRandomNumberGenerator | 0x1801198c0 | 0x1800ea330 | U | xoshiro256++ checked step by step | both |

## 4. Changed functions ranked by how much they can move simulated speed

1. **Priority-rule leaf gap search (0x180173050 → 0x1801326c0).** Medium–high at
   priority-rule junctions.
   - 2025 collects upstream vehicles and filters them as follows:
     - It skips vehicles with `+0x5d5` set.
     - It applies the `settings+0x38` filter.
     - It compares speed **signed**: `v ≤ marker+0x100/3.6`.
     - Time gap is `dist/(misest·v)`.
   - 2025 then runs a downstream pass that can reset the gap to 10000.0.
   - The 2027 visitor differs:
     - A `+0x5dd` vehicle ends the branch instead of being skipped.
     - It uses `ABS(v)`.
     - It stops early on time/min-dist and at red heads.
     - It has no downstream pass (UNPROVEN).
   - Rust follows neither: `eval` is injected.
   - **Port from 2025.**
2. **Safety-distance factor cut-in ramp (0x180042530).** High potential on weaving, merge and dense
   multi-lane links. The ramp exists only in 2027. In 2025 a vehicle that has just been cut in on
   brakes to the full gap at once.
   - Rust has the 2027 ramp, dormant: the factor callback returns 1.0, which matches neither build
     when lane-change factors are active.
   - **When this is wired in, drop the records stage.**
3. **Conflict-area "can stop" guard (0x18004a040, 0x18004d370, 0x18004dee0).** Medium: a binary
   go/hold decision at merges and crossings. 2025 releases a stopped vehicle (v = 0) at or past its
   stop point; 2027 holds it. How often this fires is unmeasured. Not ported: it sits behind
   `SumoEnv` callbacks and inputs. **Implement the 2025 form (no `v ≤ 0` early return).**
4. **Concretize fixed lane-change position (0x180189990).** Medium, UNPROVEN.
   - This decides where mandatory (route) lane changes start, and so the slowdowns before connectors.
   - The 2027 Op.dll body is not on disk.
   - Rust already follows 2025 (plain copy). No action.
5. **DoesFrontVehicleAllowLaneChange early-out (0x1801ab550).** Low–medium. 2027 refuses changes for
   members of a global set that is filled by unknown code. Rust has neither the early-out nor the
   2025 `IsOnRoute` route-end flag, and 2025 has no early-out. Port the 2025 route-end flag.

Remaining changes, low or none:
- 6. Slot 1 lateral overlap: dormant and pinned to 2025.
- 7. SchalteAlleSignalgeber block signals: only matters with block signals.
- 8. Slot 2 dv sign: opposite-direction overtaking only.
- 9. WunschSpwRichtung dwelling test: PT stops and parking lots.
- 10. Own-length distance helpers: equivalence unproven.
- 11. Signed gap wrapper: rear-Vordermann case.
- 12. Slot 3 and createVehicleInputs: ≤ 1 ulp.

## 5. What this means for the 7.25 mph MAE

- **W74 longitudinal maths is the same in both builds.** That covers slots 1–14, the standstill
  gap, the comfort gap, the thresholds, the state filler and the acceleration candidates. The live
  path already gives 2025 results where they differ (items 2 and 6 are dormant or pinned).
- So the 2027 provenance does **not** explain a car-following speed error on single-lane links.
- Build-related candidates are junction and lane-change logic: items 1, 3, 4 and 5.
- The largest known longitudinal error is in neither build. It is the Rust caller of
  `approximate_gross_safety_distance`: `vissim_secure_gap` passes speed where VISSIM passes z
  (`simulation_build_mismatch.md` §4.5).

## 6. Not proven

- WunschSpwRichtung was checked for structure, branches and constants, not instruction by
  instruction.
- `IsDwellingElement` against the PT-stop/0x28aa test (body is in Op.dll).
- The 2027 `ComputeFixedLaneChangePosition` body.
- The own-length flag equivalence (§3.3).
- The leader-length slot in 0x18004dee0.
- Whether 2027 0x180173050 has a downstream pass.
- The 2027 asm multiply order in createVehicleInputs.
- Diagnostics-only conflict functions were not diffed instruction by instruction.
