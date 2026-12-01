# Acceleration dependencies — W74 slots 13/14 callees

Source: decompiled `Simulation.dll`. Addresses image-base relative. Read-only analysis.

## 0x1800445b0 — "acceleration candidate builder"

Signature: `undef8* f(result* param_1, vehicle* param_2, other* param_3, double* state param_4, ctx param_5, code* cb param_6)`.

Field offsets recovered:
- `param_2`: +0x0c u32 id, +0x10 u64, +0x20 `**link`, +0x5dd char dir flag, +0xd8 f64 (abs speed), +0x180 f64 clamp.
- `param_3`: +0x08 char type, +0xd8 f64.
- `param_4` (state): indices 0,1,2,5 (f64).
- `param_1` result: ptr at +0, char at +8, u32 at +9, u16 at +0x0d, u8 at +0x0f, record array at +0x10 (count `param_1[0x22]` at +0x110, 32 bytes/entry: f64,f64,f64,u32), f64 at +0x118.

Direct `FUN_*` callees:

| Address | Callee | Observed behavior | Confidence |
|---|---|---|---|
| 0x180044d40 | FUN_180044d40 | Converts `param_2`'s CNetwork into a wide string (attr lookup) via ConversionRegistry; returns owned string handle | High |
| 0x180044bb0 | FUN_180044bb0 | DynAny get-string helper: extracts a `wstring` from an attribute object into param_2 | Medium |
| 0x180044a00 | FUN_180044a00 | Builds and logs a `VMessaging::Message` (0x4000) carrying the external key + converted string (side effect) | High |
| 0x1800340b0 | FUN_1800340b0 | Frees a `std::wstring` buffer (called twice) | High |
| 0x1801d8fe0 | FUN_1801d8fe0 | Pure bool from `param_3` type byte and `param_2+0x5dd` (threshold 0.1 if type==5 else 1.0) | High |

Pure arithmetic: clamping of `state[0]-state[5]` vs `state[0]-state[2]`; `cb()` minus `state[1]^2/(2*dVar15)`; clamp to `param_2+0x180`; abs of `param_3+0xd8` (or 0); quotient `(local_1a8 - abs(param_2+0xd8)) / clamped`. All in the `else` branch; the zero-speed branch is pure too except the message path.

PROVEN: offsets above; branch split on clamped value <=0; result layout; FUN_1801d8fe0 pure.
UNPROVEN: semantic names (vehicle vs behavior, what param_5 is); whether `param_2+0x20` link is always non-null; exact 32-byte record field names; message text emitted by FUN_180044a00.

Verdict: translatable with named stubs — arithmetic core is pure and small; the zero-speed branch depends on CNetwork/CLinkBase/VMessaging not ported (stub as no-op message).

## 0x180043190 — "six-double filler"

Signature: `double* f(ctx* param_1, double* out param_2, ctx* param_3, undef8* param_4, double* param_5)`.

Field offsets recovered:
- `param_1`: +0x08 `*` (dereferenced), +0x250 char flag on that.
- `param_3`: +0x260 f64, +0x268 f64.
- `param_4`: vtable slot 0 is `code*` (called as `(*param_4)(param_3, param_4[2])`), +0x10 f64 (passed as 2nd arg).
- `param_5`: f64[0..5], uses indices 0,2,3,4.
- `out`: 6 doubles (indices 0..5).

Direct `FUN_*` callees: none (only libc `ABS` and an indirect vtable call through `param_4`).

Pure arithmetic: all expressions — `dVar2 = cb(param_3, param_4[2])`; conditional uVar5/uVar6/uVar7/uVar8 from `param_3+0x260/+0x268` when `param_1+8+0x250 != 0`; `dVar1 = (0.5 - uVar7 + 2.0) * param_5[3]` clamped to >=2.0; `dVar3 = ((param_5[0]-param_5[2])/(abs(dVar2)*0.5 + (uVar5+1+uVar7)*20))^2`; outputs param_2[0]=param_2[4]=(param_5[2]+dVar2)*param_5[4], param_2[1]=param_2[3]=param_2[5]=dVar3, param_2[2]=dVar3*-2.0.

PROVEN: offsets; all arithmetic; output layout.
UNPROVEN: meaning of param_1 flag; semantic name of cb and param_5 fields; whether uVar7 is a double or int (decompiler splits it as int then re-concats — treated as f64 here).

Verdict: translatable now — pure function given a Rust `fn(param_3, f64) -> f64` callback and the flag.<|end|><|start|> assistant to=bash<|channel|>analysis <|constrain|>xml<|message|><rfl:parameter name="command">
wc -w "D:\sumo-wt\agent-w74\crates\vissim_w74\analysis\accel_callees.md"