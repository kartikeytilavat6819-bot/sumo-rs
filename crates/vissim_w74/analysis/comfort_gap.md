# W74 comfort-gap path (0x180043cf0 / 0x180043d80)

## 0x180043cf0

| Aspect | Details |
|---|---|
| Direct `FUN_*` callees (read) | `0x180043d80` only. |
| Field offsets accessed | `param1+8` (behavior ctx); behavior `+0x250` (char flag); `param3+0x270` (f64); `param5+0x30` (f64); output passed as `&local_18` (`param6` of callee). |
| Pure arithmetic | `local_18 = (flag ? param3+0x270 : 0.5) * 0.4`; `local_10 = local_18`; if `param5+0x30 >= 1.4`: `dVar1 = param5+0x30 * 0.1`; `local_10 = local_18 + 0.5 + dVar1`. |
| Object/network deps | Behavior flag and delegation to `0x180043d80`. UNPROVEN: first/fourth call constants (`0x3ff6666666666666`, `0x3fe0000000000000`) may be decompiler artifacts/mode values; `param2` semantics. |
| Verdict | Translatable with named stubs. |

## 0x180043d80

| Aspect | Details |
|---|---|
| Direct `FUN_*` callees (read) | `0x1801d79d0` (cached speed/gradient), `0x180077d50` (hash-map lookup), `0x1800c6030` (expected trajectory); plus `ABS`. |
| Field offsets accessed | behavior ctx `param1+8`; behavior `+0x250,+0x260,+0x298,+0x488(+0xa8)`; subject `param3`: `+0x268,+0xd8,+0x190,+8,+0x5dd,+0xe0,+0xe8,+0x4f8,+0x6a8,+0x40`, nested `+0x10,+0x20,+0x1f0,+0x1f8,+0x9e0,+0x208,+0x9f0`, `*(+0x208)+0x58/+0x60`; other `param4` (nullable): `+8,+0x5dd,+0xe0,+0x208,+0x18(+0x40),+0xd8`, map node `+8,+0x40`; state `param5`: indices 0,2,5,6; input `param6`: indices 0,1; result `param2`: base copy (32 B * count), `+0x100`, `+0x108`; global `*ZS`. |
| Pure arithmetic | `dVar13 = min(1.4 - behavior*0.75, abs(subject+0xd8)*0.5)`; uses `0x1801d79d0` outputs `local_208/local_200`; interpolation/clamping of `param5[6]`, `param5[5]`, `param5[0]`, `param6[0/1]`; recovery scaling `*= behavior+0x260`; trajectory branch sets `local_f8` 1/2 and `local_1f8/local_1e8/local_1f0/...`. |
| Object/network deps | `0x1801d79d0` cached distributions + `CLink` gradient; `0x180077d50` map; `0x1800c6030` trajectory; `CDrivingBehavior::{IsRecoverySlowActive,GetNetwork}`; `CNetwork::GetNetworkSimDataHandler`; virtual `+0x1b0`; global `*ZS`. UNPROVEN: `param5` reassignment, third arg to `0x1800c6030`, exact packed result fields, map type, `*ZS` meaning, behavior `+0x298` meaning. |
| Verdict | Translatable with named stubs (arithmetic core recoverable; network/map/cached-trajectory/global deps stubbed). |