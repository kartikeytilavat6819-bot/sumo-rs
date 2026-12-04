# P2 code-0/1 port, step 2: 2025 builder, Network.dll imports, wiring

Result: **the 2025 builder and both Network.dll functions are ported; codes 0/1 run the builder when
`Code01Inputs` is supplied. No caller supplies it yet, so the engine and the dense mix are unchanged.**
Dense-mix fallback ratio: **0.619 before and after** (`calls=33640 fallback=20830`, per code
`0=20830 1=0 2=0 3=12380 4=430`). `fallback_ratio_dense_mix` stays `#[ignore]`d.

The blocker is the **producer of the distribution table** (§3), not the arithmetic. The `.inpx`
parser gives (speed, cumulative share) pairs. `GetYFromDistributionAtX_in_mps` reads 3-value rows
`{x, f1, f2, f3}`. I did not map one onto the other, because that would be an approximation.

Sources (2025 install): `C:\Program Files\PTV Vision\PTV Vissim 2025\Exe\Simulation.dll` and `Network.dll`.
Disassembly: capstone 5.0.7, VA to file offset by the section table. Scripts and listings:
`C:\Users\karti\AppData\Local\Temp\opencode\p2e\` (`pe.py`, `annot.py`, `builder_a.asm`, `cached.asm`) and
`...\opencode\netdis\` (`gy.txt`, `gn.txt`, `c1.txt`, `c2.txt`).

## 1. `GetYFromDistributionAtX_in_mps` (Network.dll `0x180319830`)

Evidence: `0x180319830` multiplies `x` by `3.6` (constant at `0x18106A428`), loads `B = [A+8]` and tail-jumps
to `0x1803193A0`.

- Object: `A` = `vehicle_type + 0x60` (or `subject + 0x9c0` / `+0x9d0` overrides). `B+0x08` = element begin,
  `B+0x10` = element end, elements 0x20 bytes `{x, f1, f2, f3}` (`+0x00`, `+0x08`, `+0x10`, `+0x18`).
- `x' = 3.6 * x`. Below `x[0]` use row 0; at or above `x[N-1]` use row N-1 (flat clamp).
  Otherwise binary search (`0x180319400`) then a linear scan (`0x180319433`) for the first `J` with
  `x[J] > x'`, and `Lk = f_k[J-1] + t * (f_k[J] - f_k[J-1])`, `t = (x' - x[J-1]) / (x[J] - x[J-1])`.
- `p` (not clamped), constant `0.5` at `0x18106A2C8`: `p < 0.5` gives `L1 + 2(0.5-p)(L2-L1)`;
  `p >= 0.5` gives `L1 + 2(p-0.5)(L3-L1)`. So p=0 gives f2, p=0.5 gives f1, p=1 gives f3.
- Confidence: branches, offsets, constants and formula high. `x` units medium (the axis is compared with
  `3.6 * x`, so the axis is probably km/h). `p` as a quantile low to medium.
- Not recovered: the producer of the table (who writes `{x, f1, f2, f3}` and what f2/f3 are).

## 2. `CLink::GetNetParaGradientAtX` (Network.dll `0x18010bcc0`)

- Dispatch: `S = [L+0x228]`, `T = [S+0xE0]`, `N = dword [T+0x3C]`. `N == 1` tail-jumps to
  `0x18010bc00`; `N == 2` returns the double at `L+0xF0` (position ignored); otherwise `0.0`.
- N == 1 (`0x18010bc00`): `U = [L+0xD8]` (pointer array, `+0x18` read per element), `O` from
  `0x180109b60` (lazy getter returning `[[L+0x238]+0x10]`), `I = index(O, position)` from `0x18040bdb0`:
  `0` if `position < 0` or `C < 2`; else the smallest `i` in `[0, C-2]` with `position <= A_i`, where
  `A_0 = rec[0].f48` and `A_{i+1} = A_i + rec[i+1].f48` (stride 0x70); `C-2` if none.
  Result = `(U[I+1].f18 - U[I].f18) / rec[I].f48`. A missing element faults in C.
- Units: a raw ratio. No x100 and no atan. Most likely rise/run (dimensionless). Medium-low confidence,
  since the field names are inferred.

## 3. Distribution producer (blocker)

`GetYFromDistributionAtX_in_mps` needs the 3-value table per vehicle type. The port's `build_scenario.py`
gives desired-speed CDF points (`speedDistributionDataPoint`, uniform segments). Turning those into
`{x, f1, f2, f3}` needs the writer of the table (not in the port, not traced). **Next step:** find the
writer, most likely the `CachedFunctionWithYRangeImpl` constructor reached from the vehicle type's `+0x58`/`+0x60`
setup in `Simulation.dll`. Until then `Code01Inputs.dist1/dist2` stay empty and codes 0/1 return Unsupported.

## 4. The 2025 code-0/1 builder (port: `src/comfort_gap_2025.rs`)

Entry points and what they compute, all from the disassembly:

- Unpacker `0x18002b4a0`: `pair[0] = (behavior+0x250 ? subject+0x2b0 : 0.5) * 0.4`;
  `pair[1] = pair[0] + (p6 >= 1.4 ? 0.5 + 0.1*p6 : 0)`. `p6 = slot[6]`.
- Builder `0x18002b530`:
  - `q = min(0.5*|subject+0x128|, 1.4 - 0.75*(behavior+0x250 ? subject+0x2a8 : 0.5))`.
  - cached speed (`0x1801947f0`): `Y1 = Dist(dist1, x, p)`, `Y2 = Dist(dist2, x, p)`, `out = (Y1, Y2 - 10*g)`,
    with `x = subject+0x128` (raw), `p = GetAccelerationPValue` (types 1, 3-6: `subject+0x2b0`), `g = subject+0x238`
    if `subject+0x240 != 0`, else `GetNetParaGradientAtX(link, subject+0x10)`.
  - `ymin = min(Y1, Y2)` (the `cmova` at `0x18002b61x`).
  - A-branch (`-q > p6`): `d = 0` if `p5 > p0`; `(p0-p5)*ymin/(0.1*p5)` if `1.1*p5 > p0`; else the map
    candidate `M` (`0x18002b680`–`0x18002b727`: `min(Y2, Y1*f)` if `f > 1`, with `f = behavior+0x298`, else
    `ymin`; gate `other && 1<=other.type<=6 && other+0x5d5 == 0 && other+0x130 > 0`; keyed tree
    `other+0x250 != 0` unported, returns Unsupported). `d13 = min(-p6/ZS, d)`, `d4 = min(M, d13)`.
  - B-branch (`-q <= p6`): `-p6` if `subject.type == 4` or `subject+0x5d5`; else `pair[0]` if `0.4-q > p6`;
    else `sgn(subject+0x130 + 0.001) * pair[0]` if `q-0.4 > p6`; else `-pair[0]` if `q > p6`; else `-pair[1]`.
    `d4 = min(ymin, d13)`.
  - Recovery: `d13 *= behavior+0x260` when `IsRecoverySlowActive()` and `subject+0x6a0 > subject+0x530`
    (`0x18002b805`–`0x18002b831`; applies to both branches).
  - **Trailing = max(subject+0x1e0, d4)** (`0x18002b84b`, stored at `R+0x108`, `0x18002b9d9`).
- The count-1/count-2 records (`0x18002b882`–`0x18002b9b1`) and the trajectory call `0x1800aa840` change
  only the side output. They do not touch xmm10, so the trailing does not depend on them. Dropped (see §6).
- `ZS` is `*[0x18062d9e8]`. The port takes it as `Slot13Inputs.zs`; the 2025 value is not verified.

Unit tests in `comfort_gap_2025.rs`: distribution interpolation, p-blend and flat clamps; gradient segment
index; builder A-branch formula (0.1), B-branch negative pair (-0.2), map gate (Unsupported with a keyed
other, supported without).

## 5. Fields: source and status

| Field (2025 offset) | Used for | Source in the port | Status |
|---|---|---|---|
| `subject+0x8` type | p-value, `== 4` test | `Subject2025.type_code` | **not populated by the caller**: no 2025 vehicle fields exist yet |
| `subject+0x10` link position | gradient | `link_position` | not populated |
| `subject+0x128` x | distribution x, `q` | `Subject2025.x` | not populated |
| `subject+0x130` | B-branch sign | `field_130` | semantics unproven |
| `subject+0x1e0` | trailing init | `trailing_init` | not populated |
| `subject+0x238/0x240` | gradient override | `gradient_override` | not populated |
| `subject+0x20` chain | link profile | `link: Option<GradientProfile>` | no profile in the port: gradient 0 |
| `subject+0x2a8`, `+0x2b0` | `0.75*`, p-value | `field_2a8`, `p_2b0` | not populated |
| `subject+0x530`, `+0x6a0`, `+0x5d5` | recovery test, B fallback | `field_530`, `field_6a0`, `flag_5d5` | not populated |
| `subject+0x9c0/0x9d0`, `+0x250` | dist tables | `Code01Inputs.dist1/dist2` | **no table producer (§3)** |
| `other+0x8`, `+0x130`, `+0x250`, `+0x5d5` | map gate, map key | `Other2025` | not populated |
| `behavior+0x250/0x260/0x298` | flag, recovery scale, map default | `Behavior2025` | not populated |
| `behavior` `IsRecoverySlowActive()` | recovery | `Behavior2025.recovery_slow_active` | input; the 2027 `recovery_flag` is a different value |
| `p0`, `p5`, `p6` | builder | `Code01Inputs.p0/p5/p6` (`state[0,5,6]`) | in the port |
| `ZS` | `-p6/ZS` | `Slot13Inputs.zs` | input; 2025 value not verified |

Nothing in `acceleration_builder::SubjectVehicle` / `OtherVehicle` (the 2027 slot-14 structs) was widened.
Those structs' fields have 2027 meanings. The 2025 fields live in `Subject2025` / `Other2025`, carried by
`Code01Inputs`, which `Slot13Inputs.code01` and `StepInputs.code01` hold as `Option`.

## 6. Shortcuts that remain

- `shortcut: keyed map tree (behavior+0x468 -> +0x98, node value +0x40) not in the port`: a gate-passing other
  with `other+0x250 != 0` returns Unsupported. The lookup is not traced.
- `shortcut: link profile is only the N == 1 branch`: N == 2 (stored value at `L+0xF0`) and N >= 3 (0.0) not
  modelled; a missing profile gives gradient 0.0 (the port's network has no elevation).
- `shortcut: p-value type 2 (network path) and other types (PostAssert)`: Unsupported.
- `shortcut: side output (records, count at R+0x100) dropped`: feeds only `0x1800aa840`, not the trailing.
- Distribution tables: none supplied. This is the blocker in §3.

## 7. Measurement

- `cargo test -p vissim_w74`: all green (266 lib tests, plus integration; 1 ignored = `fallback_ratio_dense_mix`).
- `cargo test -p sumo_core --lib`: 160 passed, 0 failed.
- `cargo test -p vissim_w74 --test slot13_fallback -- --ignored --nocapture`: `calls=33640 fallback=20830
  ratio=0.619`; the `< 0.40` assertion still fails, as before. Kept `#[ignore]`d. The ignore message now states
  why.
- `python tools/vissim/fidelity_scoreboard.py`: unchanged from the baseline. Pooled link MAE **5.49** (tolerance
  <= 5.8, PASS); collisions **0** (10 seeds, PASS); SCOREBOARD 5/8 (free-speed KS, accel bins and entry-headway sd
  FAIL as before). Not measured: emergency-brake count. The scoreboard's SUMO side runs a frozen `sumo.exe`,
  and the engine's callers pass no 2025 inputs, so nothing in the run changed.

No fixture was tuned. The ratio is only lower if a faithful table is supplied.

## 8. Not checked

- The writer of the distribution table (§3) and the semantics of `subject+0x130`, `other+0x130`.
- The map tree node layout (`0x18002b6e0`–`0x18002b722`; the key comparison and the value offset were
  read, not validated against a live tree).
- Whether the 2025 `ZS` global equals the value the caller passes.
- Whether `IsRecoverySlowActive` (Network.dll `0x1803f2958`) equals the 2027 `recovery_flag`.
- The dense-mix run's emergency-brake count (not reported by the scoreboard).
