# P2 slot-13 fix: what CDrivingBehavior +0xa8 is, value used, before/after

## What +0xa8 is

`CDrivingBehavior + 0xa8` is a double in metres, used as the **free-road default of state[0]** (the gap to
the predecessor).

- `D:\ptv-re\decomp\Simulation2025\functions\0x18002a2c0.c:45-46` (slot 1, state extract): with no leader
  (`param_3[1] == 0`), `*param_2 = *(*(param_1+8) + 0xa8)`.
- `D:\ptv-re\decomp\Simulation2025\functions\0x18002aaa0.c:47` (slot 13 selector): `*(*(param_1+8)+0xa8) <= p0`
  routes to code 0 (network path). With no leader, `p0 == +0xa8`, so the free-road case takes code 0.

**Attribute: not proven; inferred as `LookAheadDistMax`.**

- The decompile contains no store to +0xa8 and no getter that returns it, so the offset-to-attribute link
  cannot be read directly. The setter `SetLookAheadDistMin` (`Network/decompile-index.json`, 180a79bf0) is in the
  index, but its file is missing from `Network/functions`. `SetLookAheadDistMax` has no index entry at all.
- Registration: `from_vm/NetworkAttrIF/functions/180061fe0.c` binds `SetLookAheadDistMax_exref` (around line 3048)
  and `SetStandstillDistance_exref` (around line 4194) through the generic double get/set wrappers
  `FUN_180098a80` / `FUN_180098b50`.
- Supporting evidence: `analysis/attr_defaults_values.md` §4 (sibling work) cites the `CDrivingBehavior` initializer
  `180a76a30.c:29-30`. It writes `0.0` at +0xa0 and `250.0` at +0xa8. The +0xa0 store is bound to
  `SetLookAheadDistMin` (`180a79bf0.c:13`, writes this+0xa0), so the pair is LookAheadDistMin/Max.
- Why LookAheadDistMax: VISSIM's look-ahead distance is the range over which a driver looks for a leader, so
  with no leader in range the gap is that distance. Standstill distance (0.5 m) cannot be a free-road gap,
  since the code-0 test then would not hold for normal speeds.
- Confidence: LIKELY, not PROVEN. The `SetLookAheadDistMax` setter was not located, so the +0xa8 binding is
  unconfirmed. Confirming it needs that setter's body, or the `Network` build's store to +0xa8.

## Value used

`250.0` m, the `lookAheadDistMax` default in the scenario (`tools/oracle/import_cases/vissim_leftist_conflictarea/vissim.inpx`,
`<drivingBehavior ... lookAheadDistMax="250.000000">`). Every driving behaviour in the two `vissim.inpx` files
has the same value. Only one behaviour (`Radweg`) has `lookAheadDistMin="10"`, which is not used here.

The value is a constant in `mscf_model_wiedemann.rs::vissim_sumo_input` (`speed_limit: 250.0`), marked with a
`shortcut:` comment. The per-behaviour value is not read from the scenario. The `_max_speed` parameter is now
unused and is still passed through the callers.

## Before / after

Test: `crates/vissim_w74/tests/slot13_fallback.rs::fallback_ratio_dense_mix` (33,640 calls, `#[ignore]`d).

| | speed_limit | fallback ratio | code 0 | code 3 | code 4 |
|---|---|---|---|---|---|
| before | 13.9 (max speed) | **0.947** | 31848 | 1362 | 430 |
| after | 250.0 (+0xa8) | **0.619** | 20830 | 12380 | 430 |

The after value matches the floor predicted in `p2_slot13_rootcause.md` §3 (about 0.62). The test still fails
(needs < 0.40), and that is expected. The remaining 0.62 is code 0 from `p1 < s5`, which takes the
network/comfort-gap path (`crates/vissim_w74/src/slot13.rs:129`). That path is not ported.

## Test status

- `cargo test -p vissim_w74`: all suites pass. The ignored red test is still ignored and still fails when run
  with `--ignored` (0.619 >= 0.40), as expected.
- `cargo test -p sumo_core --lib`: 160 passed, 0 failed, 2 ignored. The one test that pinned the old behaviour
  (`vissim_full_model_unsupported_uses_sumo_fallback`, which forced the unsupported path with `max_speed = 1.0`)
  now uses a 300 m gap, which is beyond the 250 m limit.

## Not checked

- Whether `LookAheadDistMax` is the attribute at +0xa8 (see above).
- The 2027 slot-13 decompile (`0x1800433a0`).
