# VISSIM RNG — algorithm and stream ownership

Scope: `D:\ptv-re\decomp\Simulation\functions` and `D:\ptv-re\decomp\Network\functions`.
Source binary SHA-256 (Simulation.dll): `E451254E…A5A313BFDF0A50`.

## 1. Algorithm — recovered: xoshiro256++

VISSIM's RNG is **xoshiro256++ (xoshiro256plusplus)**, not Mersenne Twister.

- Symbol `MATHBASE.DLL::RNGs::xoshiro256plusplus::xoshiro256plusplus`
  (`Simulation\decompile-index.json`). The core lives in `MATHBASE.DLL`, which is
  **not decompiled** in this tree; only call sites and inlined steps are present.
- The MT19937 constants `0x6C078965` / `0x9908B0DF` / `0x9D2C5680` / `0xEFC60000`
  appear **nowhere** in either directory — MT19937 is definitively absent.
- The `next()` step is inlined in `TEchtesFahrzeug::SetRandomNumberGenerator`
  (`0x1801198c0.c`): `rotl(x,23)`, `rotl(x,45)`, and `s[1]<<17` — the exact
  xoshiro256++ signature. Output-to-double is the standard top-53-bit mapping:
  `(rotl(s0+s3,23)+s0) >> 11) * 2^-53` (constant `1.1102230246251565e-16`).
- Distribution wrappers are `UTILITIES.DLL::VUtils::{CUniformDistribution,CNormalDistribution}::Sample`
  (external; bodies not in this tree).

## 2. Seed handling and per-object streams

- **Master seed**: `CSimulationBase::SetRandomSeed(int)` stores a 32-bit int at
  `this+0x44` (`Network\0x180b91d60.c`). The meso init
  (`Simulation\0x180262b90.c`) reads `*(uint*)(CSimulation+0x44)` as the seed.
- **Seed-container expansion** (stream splitting, `0x180262b90.c`): a
  splitmix64-style mixer, **not** the canonical golden-ratio splitmix64:
  `x = (x ^ (x >> 62)) * 0x5851F42D4C957F2D + i`, iterated to fill a container
  (`ToSeedContainerImpl::SingleValueToContainer`), then each element seeds a
  separate `xoshiro256plusplus`. Reproduction must use this exact formula.
- **Stream ownership**: `CSimulationRNG` is a 4×u64 state passed **by value**.
  `TEchtesFahrzeug::SetRandomNumberGenerator` copies the 4 words into the
  vehicle at `+0x228..+0x240` and immediately advances one draw;
  `GetRandomNumbers` returns `&vehicle+0x228` — each vehicle carries its own
  **live, inline** xoshiro256++ stream. Meso nodes embed one at `+0x18`
  (`CMesoNode::CMesoNode`, seeded with value `1`). Streams are duplicated via
  `CSimulationRNG::CreateCopy` / `CreateFromRNG`.

## 3. Random call sites in the W74 path

**None.** All 15 `CWiedemann74InteractionModel` vtable slots (and the ported
`acceleration_builder`, `platoon`, `closing_threshold`, etc. at
`0x180042d40`–`0x1800442a0`) contain no reference to `CSimulationRNG`,
`xoshiro`, `rand`, `Seed`, `Normal`, or `Uniform`. The W74 car-following core is
deterministic given its input state arrays. The README's "slot 7 … random/edge
lookup" is a stale label — the ported `closing_threshold.rs` is a *cached edge*
lookup. RNG enters only **upstream** (state arrays / speed distributions fed
into W74) and in **lane change** (`ILaneInfoConcretizer::StochasticChoiceMode`
wraps `CSimulationRNG`), meso, and pedestrian paths.

## 4. Can streams be reproduced without the full object graph?

**Partially.** The RNG primitive is trivially reproducible: xoshiro256++ is a
public-domain, 4×u64 algorithm with the standard `next()` and the recovered
seed mixer above. Bit-exact **stream** reproduction, however, depends on the
**draw schedule** — which object calls `next()` in what order, how `CreateCopy`/
seed containers split streams across vehicles, nodes, and lane-change decisions.
That schedule lives in the un-decompiled `MATHBASE.DLL`/`UTILITIES.DLL` bodies
and the full simulation graph.

## 5. Recommendation

- **RNG core: portable now.** Implement xoshiro256++ plus the recovered
  `(x ^ x>>62)*0x5851F42D4C957F2D + i` seed mixer and the `(x>>11)*2^-53` double
  mapping in Rust; it is fully self-contained (no C++ object graph needed).
- **Full stream match: blocked — requires runtime capture.** To match VISSIM's
  exact sequence you must record the draw order/stream-splitting at runtime
  (instrumentation or a capture of `CSimulationRNG` transitions), because the
  per-object stream topology and scheduling are not recoverable from these
  directories alone.

Key files: `Simulation\0x1801198c0.c` (inline next), `Simulation\0x180262b90.c`
(seed container), `Network\0x180b91d60.c` (master seed), `Simulation\decompile-index.json`
(`MATHBASE.DLL::RNGs::xoshiro256plusplus`).
