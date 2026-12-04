# P2 port: slot-13 code-0/1 path (2025 build) — disassembly evidence and status

Result: **not ported; no engine code changed.** The fallback ratio is still **0.619**
(`calls=33640 fallback=20830`), and `fallback_ratio_dense_mix` stays `#[ignore]`d. The disassembly below
settles the output of codes 0/1 and the trailing formula. The port itself is blocked on inputs listed in §6.

## 0. Sources and method

- Build: `C:\Program Files\PTV Vision\PTV Vissim 2025\Exe\Simulation.dll` (the build VISSIM runs here).
  Not `D:\ptv-re\bin\Simulation.dll`: that file is the **2027** build (SHA-256 `e451254e…`).
- Disassembly: capstone 5.0.7 over the PE file, VA → file offset by section table. Listings are in the
  session scratch dir (`slot13_full.asm`, `unpack.asm`, `builder.asm`, `cached.asm`).
- Pseudocode: `D:\ptv-re\decomp\Simulation2025\functions\0x18002aaa0.c`, `0x18002b4a0.c`, `0x1801947f0.c`.
- Constants read from the image: `DAT_180469d58 = 0.5`, `DAT_180469d40 = 0.4`, `DAT_180469dd8 = 1.4`,
  `DAT_180469d08` (see §2), `DAT_180469da8 = 1.0`, `DAT_180469ea8 = 10.0`.

## 1. Code 0/1 output = trailing double of the builder (confirmed on disassembly)

Dispatcher `0x18002aaa0`, code-0/1 branch at `0x18002ae63`:

| Step | Instruction effect | Meaning |
|---|---|---|
| 0x18002ae63–ae77 | `rcx=this`, `rdx=&R` (`rsp+0x60`), `r8=[param_3]` (subject), `r9=[param_3+8]` (other), `[rsp+0x20]=param_4` (slot array), `call 0x18002b4a0` | builds into `R` |
| 0x18002ae7c | `xmm0 = [rbp+0x68]`, with `rbp = rsp+0x100` after the prologue | = `[R+0x108]` |
| 0x18002ae8a | `[param_2] = xmm0` | `*param_2 = trailing` (acceleration) |
| 0x18002ae8e | `call 0x180028060(param_2+0xf, R)` | copies the record side output |
| 0x18002ae93 | `byte [param_2+4] = 0` | |

Unpacker `0x18002b4a0`: `rdx` passes through as the builder's `out`. It sets `[rsp+0x30] = xmm1` and
`[rsp+0x38] = xmm1'`, a pair `{local_18, local_10}`, and calls the builder with `rcx=this`, `rdx=R`,
`r8=subject`, `r9=other`, stack5 = slot array, stack6 = `&pair`.

Builder `0x18002b530` entry: `r13=rcx` (this), `r14=rdx` (out), `rdi=r8` (subject), `rsi=r9` (other),
`r12=[rbp+0xe0]` = stack5 = slot state array (7 doubles), `r15=[rbp+0xe8]` = stack6 = pair.

**Decompile error.** Ghidra's `FUN_18002b530(DAT_180469dd8, param_2, dVar1, DAT_180469d58, param_5, &local_18)`
drops `r8` and `r9` (subject and other) and passes `this` as a double constant. The true argument list is
`(this, out, subject, other, slot[], pair*)`. Also, `DAT_180469d58` is **0.5**, not 1.4 as
`p2_code0_path.md` §4d says; 1.4 is `DAT_180469dd8`.

Builder stores: count at `[R+0x100]` (`0x18002b9b1`), records by `memcpy(R, buf, count<<5)` (`0x1803a7112`),
and the trailing at `[R+0x108] = xmm10` (`0x18002b9d9`). Win64 keeps xmm6–xmm15 across calls, so
`xmm10` survives the trajectory call `0x1800aa840` and the memcpy.

So **acceleration(code 0/1) = `[R+0x108]` = trailing**. The `Slot13Outcome` for codes 0/1 should carry
the trailing as `acceleration` and the records as side output. This matches `p2_code0_path.md` §2.

## 2. Trailing formula (2025): `max([subject+0x1e0], d4)`

- `0x18002b605`: `xmm10 = [subject+0x1e0]`.
- `xmm9` after the A/B branches and the map factor: `d4`. `0x18002b839`: `minsd xmm9, xmm6`, where `xmm6` is
  the branch's d12 state (A-branch: `min(-state[6]/ZS, d13)`), times `[behavior+0x260]` when the recovery
  test at `0x18002b805` holds.
- `0x18002b84b`: `maxsd xmm10, xmm9` → `xmm10 = max([subject+0x1e0], d4)`. This is `d1`.
- `d1` is then used by the count-2 ratio (`divsd … xmm10` at `0x18002b8c4`) and is the trailing.

The 2027 Rust port (`comfort_gap_real.rs:165`) uses `d_var1 = max(subject.field_0x190, d4)`. The 2025 build
has the same shape with the field at **`+0x1e0`**. This is not a missing term; the **field offset differs by
build**, and `+0x190` does not appear in the 2025 builder at all. The `p2_code0_path.md` §2 question
("2025 `max(+0x1e0, d1)` vs Rust `d_var1`") is answered: same form, different struct layout.

**Consequence:** `comfort_gap_real.rs` is a port of the 2027 builder. Its `SubjectVehicle`/`OtherVehicle`
offsets (`+0xd8 +0xe0 +0xe8 +0x190 +0x268 +0x4f8 +0x5dd +0x6a8`, …) are 2027 offsets. The 2025 builder reads
a different set (§5). The 2025 code-0/1 path therefore cannot reuse `build_comfort_gap` by field name. It needs
its own 2025 port with 2025 offsets. The engine currently mixes the two builds (the selector is shared, see §7).

## 3. Cached speed: `0x1801947f0` (2025) — structure and callers

Builder call `0x18002b5d3`: `rcx=&out[2]`, `rdx=subject`, `xmm2 = [subject+0x128]` (raw, unmasked; the
`andps` mask is applied only to the copy in `xmm7`). The cached function uses `xmm2` as `x`.

Cached function (Simulation.dll 2025):
- `p = FUN_180194700(subject)` = `GetAccelerationPValue`: type `[subject+8]` ∈ {1,3,4,5,6} → `[subject+0x2b0]`;
  type 2 → a network path (`CVehicleTypeBase::GetNetwork` …, not traced); other → `PostAssert` (`interakt.cpp`).
- Gradient: `[subject+0x240] != 0` → `g = [subject+0x238]`; else `g = CLink::GetNetParaGradientAtX([[ [subject+0x20] ]+0x18], [subject+0x10])`
  (null link → null pointer passed).
- `dist1 = ( [subject+0x9c0] ?: [[subject+0x250]+0x60] ) + 0x60`; `Y1 = GetYFromDistributionAtX_in_mps(dist1, x, p)`.
- `dist2 = ( [subject+0x9d0] ?: [[subject+0x250]+0x58] ) + 0x60`; `Y2 = GetYFromDistributionAtX_in_mps(dist2, x, p)`.
- Output: `out[0] = Y1`, `out[1] = Y2 − 10.0·g` (`0x180469ea8 = 10.0`).

Both `GetYFromDistributionAtX_in_mps` and `GetNetParaGradientAtX` are **imports from `Network.dll`** (IAT
`0x1803eff90` and `0x1803ee8e0`), not in Simulation.dll. `Network.dll` in the 2025 install
(SHA-256 `294ca2c6…`) matches the decompile index. The index lists `GetYFromDistributionAtX_in_mps` at
`0x180319830` and `GetNetParaGradientAtX` at `0x18010bcc0`, but neither `functions/*.c` file is on disk
(`D:\ptv-re\decomp\Network\functions\` has `0x180319820.c` only nearby). They need a disassembly pass, not
the pseudocode.

Note: `p2_code0_path.md` said the two cached objects sit at vehicle-type `+0x58/+0x60`. More exactly, the
vehicle type's `+0x58`/`+0x60` are pointers, and the `CachedFunctionWithYRangeImpl` is at `+0x60` inside
the object they point to.

## 4. Map lookup (gate, 0x18002b680–0x18002b727)

The map factor applies only inside the A-branch sub-case `1.1·p5 <= p0` (`0x18002b664`), and only when all of
the following hold (verified on disassembly):
- `other` non-null (`test rsi,rsi`);
- `1 <= other[+8] <= 6` (`dec al; cmp al,5; ja`);
- `other[+0x5d5] == 0`;
- `other[+0x130] > 0`.

Then `factor = behavior[+0x298]` if `other[+0x250] == 0`; otherwise a keyed lookup of `other[+0x250]` in the tree
at `behavior[+8] + 0x468 → +0x98`. A found node gives `(node[+0x28])[+0x40]`; a miss keeps `behavior[+0x298]`.
The tree walk is not fully traced (node layout not read).

If `factor > 1.0` (`0x18002b727`, constant `1.0`), `local_208 *= factor` and `d4 = min(local_200, local_208)`.

For the dense mix, `other[+8]`, `other[+0x130]`, `other[+0x250]` and `other[+0x5d5]` are not in the port's
input, so whether the lookup is reached is **undecidable from the current inputs**. Gating condition stated; the
map is not ported.

## 5. Fields the 2025 builder reads (offsets from `builder.asm`)

- Subject (`rdi`/`r8`): `+0x8` type, `+0x10` link position, `+0x20` link chain, `+0x88`, `+0x128` (`x`),
  `+0x138`, `+0x1d0`, `+0x1e0` (trailing init), `+0x238/+0x240` (gradient override), `+0x250` (vehicle type),
  `+0x2a8`, `+0x2b0` (p-value), `+0x530`, `+0x5d5`, `+0x6a0`, `+0x9c0`, `+0x9d0`.
- Other (`rsi`/`r9`): `+0x8`, `+0x18` (map node chain), `+0x128`, `+0x130`, `+0x250`, `+0x5d5`.
- Behavior (`[rcx+8]`): `+0x250` (flag), `+0x260` (recovery scale), `+0x298` (map default), `+0x468`
  (map container), `+0x298` read also in the A-branch.
- Globals: `ZS` (`[rip+0x60229f]` → `*ZS`), `1.0`, `10.0`, `0.5`, `0.4`, `1.4`, `0.1`.
- Slot state (`r12`): `[0]` p0, `[1]` p1, `[5]` p5, `[6]` p6. Pair (`r15`): `[0]`, `[1]` (`param6_0/1`).

None of these exist in `slot13::SubjectVehicle` / `OtherVehicle`, which carry only `route_coord`,
`min_acceleration`, `direction_flag` and `vehicle_type`/`route_coord`/`speed`. The 2027 structs in
`comfort_gap_real.rs` carry a different offset set.

## 6. What is missing to finish (exact inputs)

1. **Distribution objects and Y lookup.** `GetYFromDistributionAtX_in_mps` (Network.dll `0x180319830`) needs its
   disassembly, and the per-vehicle-type distribution objects at `[type+0x58]`/`[type+0x60]` need their
   source: the `.inpx` desired-speed distribution. The port parses that
   (`tools/vissim/build_scenario.py`), but no `CachedFunctionWithYRangeImpl` (the X axis, the cache, the
   quantile form) is built from it.
2. **Link gradient.** `CLink::GetNetParaGradientAtX` (Network.dll `0x18010bcc0`), plus the link chain
   `[subject+0x20]` → `[ptr]+0x18`. The port's network model has link geometry but no per-link gradient.
3. **p-value.** `GetAccelerationPValue` type-2 path (`CVehicleTypeBase::GetNetwork` and the network field read).
4. **Map tree.** Node layout for `behavior+0x468 → +0x98`, and the lookup loop.
5. **Vehicle fields.** The §5 list, plumbed from `sumo_core` (`step.rs`, `mscf_model_wiedemann.rs`). None is in
   `slot13::SubjectVehicle` yet.
6. **A 2025 builder port** with 2025 offsets (the arithmetic in §2 and §1 is clear from the disassembly).
   `comfort_gap_real::build_comfort_gap` is the 2027 builder and cannot be reused by name.

I did **not** substitute defaults for items 1–2. A default distribution or gradient would give a
trailing acceleration that is a guess, and the ratio would then pass by construction. That is the
fixture-tuning the task rules out. "Return the decompile's default" applies to fields with no source; the
distribution and gradient do have one (items 1–2).

## 7. Selector check (shared between builds)

The 2025 dispatcher's state-code selector (`0x18002aaa0`) matches the Rust `slot13.rs` selector and the
test's `code()`: `p5 < p0 || p1 <= -2` → outer test; `s0 < p0` / `s4 < p0` / `speed_limit <= p0` → 0;
`s5 <= p1` → 3 or 1 (`p1 < s1`); `s2 <= p1` → 3 or 2; else 1; outer else 4. Codes 0/1 both go to the builder
(`0x18002ae63`). Code 2 is the cached-speed path (`0x18002ad02`), not in the dense mix.

## 8. Measurement

- Baseline re-run (`cargo test -p vissim_w74 --test slot13_fallback -- --ignored --nocapture`):
  `calls=33640 fallback=20830 ratio=0.619`; per code `0=20830 1=0 2=0 3=12380 4=430`. The panic at
  `slot13_fallback.rs:96` is the expected `< 0.40` assertion.
- All 20830 fallback calls are code 0, so the ratio falls only when code 0 yields an outcome.
- The dense scenario end-to-end run and the fidelity scoreboard were **not run**: no engine behaviour
  changed, so they would only reproduce the baseline.
- The un-ignore condition (faithful port < 0.40) is not met. The test stays `#[ignore]`.

## 9. Not checked

- The `GetYFromDistributionAtX_in_mps` and `GetNetParaGradientAtX` bodies (§3 blockers).
- The type-2 branch of `GetAccelerationPValue`, and the tree node layout (§4).
- The dispatcher's code-2 path (`0x18002ad02`) and whether its `FUN_1801947f0` argument (masked `x` per the
  Ghidra text) matches the builder's raw `x`. This does not affect the dense mix, which has no code 2.
- The 2027 Rust `build_comfort_gap` arithmetic was not re-verified against the 2027 disassembly.
