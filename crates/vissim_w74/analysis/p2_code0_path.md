# P2 follow-up: the slot-13 code-0/1 path (network / comfort-gap / cached-speed)

Result: **not ported.** No Rust changed. The fallback ratio is still **0.619** and
`fallback_ratio_dense_mix` stays `#[ignore]`d. The path is blocked on inputs the slot-13 interface does not
carry (cached distributions, a map node) and on subject/other vehicle fields that are not plumbed through.

## 0. Current number (re-run 2026-12-03)

`cargo test -p vissim_w74 --test slot13_fallback -- --ignored --nocapture`:
`calls=33640 fallback=20830 ratio=0.619`; per code `0=20830 1=0 2=0 3=12380 4=430`.
This matches `p2_slot13_fix.md` (after). Before the speed_limit fix it was 0.947.

## 1. Where code 0/1 is handled (task premise corrected)

The brief says the acceleration for codes 0/1 is produced by a caller of `0x18002aaa0`. It is not. The
dispatcher itself builds the result, in its own body:

- 2025 `Simulation2025/functions/0x18002aaa0.c` lines 87–92: for `cVar9 == 0 || 1`,
  `FUN_18002b4a0(param_1,&local_278,*param_3,param_3[1],param_4)`, then `*param_2 = local_170`,
  then `FUN_180028060(param_2+0xf,&local_278)`, then `*(param_2+4) = 0`.
- 2027 counterpart `Simulation/functions/0x1800433a0.c` lines 89–94: the same shape, calling
  `FUN_180043cf0` and reading `local_70`.

Call chain (2025 → 2027 pairing from `analysis/simulation_build_mismatch.md` §3):

| Step | 2025 | 2027 | Role |
|---|---|---|---|
| unpacker | `0x18002b4a0` (136 B) | `0x180043cf0` | time-gap / threshold arguments, calls builder |
| builder | `0x18002b530` (1255 B) | `0x180043d80` | comfort-gap builder; the Rust port is `comfort_gap_real.rs::build_comfort_gap` |
| cached speed | `0x1801947f0` (248 B) | `0x1801d79d0` | two distribution lookups + gradient |

The caller search (`Grep` for `18002aaa0` in `Simulation2025/functions`) timed out and returned only the
definition. It is not needed: the code-0/1 path does not depend on finding a caller.

## 2. Output of codes 0/1 (resolved by frame arithmetic, verify on disassembly)

The caller reads `*param_2` from `local_170` (2025) / `local_70` (2027). Ghidra shows no store to these
in the code-0/1 branch, because the builder's writes are not modelled. Frame offsets settle it:

- The builder's result buffer is `&local_278` (2025) and `&local_178` (2027), and the decompile's builder
  writes its trailing double at `result + 0x108` (2025 `0x18002b530.c:210`).
- `local_278 + 0x108 = local_170` and `local_178 + 0x108 = local_70`, under Ghidra's convention
  `address = frame_base − offset`.

So **acceleration(code 0/1) = trailing value of the comfort-gap builder**. The 32-byte records at
`result + 0 … 0x100` are side output, copied to `param_2 + 0xf`. The `Slot13Outcome` for codes 0/1 would
therefore carry the trailing double as `acceleration`, and the records as a side result.

Caveats:
- This rests on Ghidra naming, not on disassembly. Confirm it at `0x18002aaa0` (code-0 branch) before porting.
- 2025 trailing is `max(*(param_3+0x1e0), d1)` (`0x18002b530.c:58, 161–163, 210`). `comfort_gap_real.rs`
  sets trailing = `d_var1` with no `+0x1e0` term. Either the 2027 build differs or the Rust port is missing a
  term. Not resolved here.

## 3. What is already in the repo

- `crates/vissim_w74/src/comfort_gap_real.rs::build_comfort_gap` ports the 2027 builder arithmetic and
  returns `trailing`. Its trajectory mutation (`FUN_1800c6030` in 2027, `FUN_1800aa840` in 2025) is a
  `shortcut:` skip. That mutation touches only `rec0`/`rec1`, not `trailing`, so it does not change the
  acceleration value.
- It is **not wired** into `slot13.rs` or `step.rs`. Its fields are mostly marked UNPROVEN.

## 4. What blocks the port

a. **Cached speed (`0x1801947f0` / `0x1801d79d0`).** It returns
   `(dist1.GetYFromDistributionAtX_in_mps(x, v), dist2.GetYFromDistributionAtX_in_mps(x, v) − gradient·10)`,
   where `dist1/dist2` are `CachedFunctionWithYRangeImpl` objects at vehicle-type `+0x58/+0x60` (2025), and
   `gradient` comes from `CLink::GetNetParaGradientAtX`. These are network / vehicle-type data.
   `local_208/local_200` feed `d_var3`, `d_var4` and `d_var1`, so trailing depends on them directly.
   `analysis/state_helpers.md` already records this class as not translatable standalone. Nothing in the
   Rust slot-13 inputs carries it.

b. **Map lookup (`0x180077d50` in 2027).** It supplies the `map_node +0x40` factor used when another vehicle
   is present. Network data, not ported.

c. **Field plumbing.** The builder reads about 25 subject / other / behavior fields (2025 offsets such as
   `+0x128`, `+0x130`, `+0x1e0`, `+0x250`, `+0x2a8`, `+0x5d5`, `+0x6a0`). `slot13::SubjectVehicle` has only
   `route_coord`, `min_acceleration` and `direction_flag`. `sumo_core` `mscf_model_wiedemann.rs` would need
   to supply the rest through `step.rs`.

d. **The decompile's call boundary is mis-typed.** `0x18002b4a0` calls `0x18002b530` with `DAT_180469dd8`
   (1.4) as its first integer argument, and the same happens with `DAT_180469d58`. The real argument
   mapping has to come from disassembly before any port of that call can be trusted.

## 5. What would finish it

1. Disassemble `0x18002aaa0` code-0/1 branch and the entry of `0x18002b530`: fix the argument mapping and
   check trailing = `max(+0x1e0, d1)`.
2. Port `CachedFunctionWithYRangeImpl::GetYFromDistributionAtX_in_mps` and find the source of the vehicle-type
   distributions (`+0x58/+0x60`) in the network attributes (see `attr_defaults_values.md`).
3. Port the map lookup, or show it is not reached for the test mix.
4. Widen the slot-13 inputs with subject/other fields, and add a code-0/1 outcome that carries the trailing
   value to `step.rs`.
5. Only then un-ignore `fallback_ratio_dense_mix`. Its `c <= 2` and `Unsupported` assertions must change with
   the new outcome. Do not change the fixture to hit 0.40.

## 6. Not checked

- No disassembly was read. Everything above is from Ghidra pseudocode and frame arithmetic.
- The full model on the dense scenario was not run, since no code changed.
