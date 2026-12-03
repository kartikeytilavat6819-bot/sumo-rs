# VISSIM 2025 RNG from the MathBase decompile

Sources: `D:\ptv-re\decomp\MathBase2025` (Ghidra), `Utilities2025`, `Simulation2025`; instructions checked
with capstone against `D:\ptv-re\bin\MathBase2025.dll` and the installed
`C:\Program Files\PTV Vision\PTV Vissim 2025\Exe\{MathBase,Simulation}.dll`. The installed MathBase.dll is
byte-identical to `MathBase2025.dll`. (`D:\ptv-re\bin\Simulation.dll` is a different build: its addresses do not match.)

## 1. Generator: xoshiro256++ (proven)

MathBase exports only the constructors and `Jump128`/`Jump192` (`0x18001f2f0`/`0x18001f410`). `next()` is a header
template, inlined into every caller. Each inlined copy is the reference xoshiro256++ step:
`r = rotl(s0+s3,23)+s0; t = s1<<17; s2^=s0; s3^=s1; s1^=s2; s0^=s3; s2^=t; s3 = rotl(s3,45)`.
Inlined copies checked: Simulation `0x1800ea330` `TEchtesFahrzeug::SetRandomNumberGenerator`, and Utilities
`0x180042560` `CSimulationRNG::CreateFromRNG`, `0x18002d340` uniform, `0x18002ce00` normal and `0x18002d280` neg-exp.
Double: `(r >> 11) * 1.1102230246251565e-16`. This constant (2^-53) is inline in Utilities, and Simulation
loads it from `DAT_180469c50` (bytes `000000000000a03c` read from the 2025 DLL).

## 2. Seeding (rng.rs was wrong; now fixed)

| Ctor | Address | Algorithm |
|---|---|---|
| `xoshiro256plusplus(u64)` | `0x18001eed0` | `s[i] = f(prev + 0x9e3779b97f4a7c15)`, where `prev` is the seed and then the previous **output**. `f` is the splitmix64 finaliser (`>>30 *0xbf58476d1ce4e5b9 >>27 *0x94d049bb133111eb >>31`). Confirmed in the assembly: `add rax, r10` is applied to the output. |
| `(const vector<u64>&)` / `(const array<u64,4>&)` | `0x18001f030` / `0x18001f190` | randutils `seed_seq_fe<8,u32>`. `FUN_18001f530` = `mix_entropy` (INIT_A `0x43b0d7e5`, MULT_A `0x931e8875`, mix `0xca01f9dd`/`0x4973f715`, shift 16). Inputs are each word's low half, then its high half. Then `generate` (INIT_B `0x8b51f9dd`, MULT_B `0x58f38ded`), packed as `s[i] = w[2i]<<32 \| w[2i+1]` (checked in the asm). |
| all-zero result (both) | — | falls back to `{0x921a57a00e60dca8, 0xd50e9a802ce54c10, 0x77910cd8ac9ca3bc, 0xbd51916f35271ffc}` |

The old rng.rs mixer, `x = (x^(x>>62))*0x5851F42D4C957F2D + i`, is **not** an RNG seed mixer. It is the
`std::mt19937_64` state initialisation. In Simulation `0x180395340`, called from `0x180219980` with
`CSimulation+0x44` (the master seed), a `mt19937_64(seed32)` is built (n=312, matrix `0xb5026f5aa96619e9`,
standard tempering). Each `CMesoNode` (stride 200, RNG at `+0x18`) is then reseeded with
`xoshiro256plusplus(mt())`. `CMesoNode::CMesoNode` (`0x180247840`) first seeds its RNG with `xoshiro(1)`.

`CSimulationRNG` (Utilities): `CreateCopy` `0x1800426b0` copies the state. `CreateFromRNG` `0x180042560`
takes 4 raw draws from the parent and seeds the child via the array ctor. The private ctor `0x1800426d0` is the
vector ctor. Simulation builds the seed vectors in `FUN_18001ce30`: `[.., seed int, CNetObjectKey words
(SingleValueToContainer 0x18000b160), salt]`. The exact leading words are garbled in Ghidra and not recovered.

## 3. Distributions (Utilities, ported to rng.rs)

- `CUniformDistribution::Sample` `0x18002d340`: `u*(hi-lo)+lo`.
- `CNormalDistribution::Sample(mean, sd, lo, hi, rng)` `0x18002ce00`: Marsaglia polar with
  `v1 = 2u1-1`, `v2 = 2u2-1`, `q = v2²+v1²`, rejecting `q >= 1`. Only the first variate is used:
  `sqrt(-2 ln q / q)*v1*sd + mean`, then `z > hi → hi`, `z < lo → lo`.
- `CNegExpDistribution::Sample` `0x18002d280`: redraw while `u <= 0`, then `min(-ln(u)*mean, upper)`.

`z_sample::sample_z` uses Box-Muller (`cos`, both uniforms), **not** VISSIM's polar method. Left unchanged here.
`Xoshiro256pp::normal(0.5, 0.15, 0.0, 1.0)` is the VISSIM-faithful replacement if W74 `z` is drawn that way.

## 4. rng.rs changes

`from_seed` now follows `0x18001eed0` (the old guessed mixer is removed). Added: `from_seed_words`
(seed_seq_fe path), `create_from_rng`, `uniform`, `normal`, `neg_exp`, and the zero-state fallback.
`next_u64`/`next_f64` were already correct, and their UNPROVEN marks are removed. One shortcut remains:
Rust `ln` vs MSVC `log` may differ by 1 ulp.
The pinned seed-42 values in `tests/engine_determinism.rs` were updated to the new stream.

## 5. Reference (standalone Python, scratch `%TEMP%\rngref\ref.py`, written from the decompile)

```
seed 1 state ['0x910a2dec89025cc1', '0x5e41ab087439611e', '0xb18a02f46d8d86c3', '0xe28195ddd9ee4956']
 raw ['0x763ba63f94bc22a2', '0x96606b4e465ede1e', '0xcb6595f841d565d9', '0x1cdec371e7b21b81', '0x5a62ab9f244b1f29']
 f64 ['0.46184767772932434', '0.5874087396717828', '0.7945188265892589', '0.11277410059819493', '0.35306809077546253']
seed 42 state ['0xbdd732262feb6e95', '0x57e1faba65107204', '0x6310bf04d8207f46', '0xc16129ecd0dc5b93']
 raw ['0xc757960b442b0ac3', '0x4bb22a7f77ff8c6c', '0x4950439d3c5eafe', '0xb769fb44902f2dc2', '0x50faec90f6656078']
 f64 ['0.7786802079682894', '0.295687347526835', '0.017898811452844776', '0.7164608995810197', '0.31632879771350053']
create_from_rng(from_seed(1)) state ['0x15a4d2a1767f1be', '0x48eb05a61c84bee0', '0xa36232f515f2364', '0x9bc75a38100e1134']
 child raw ['0xb26e082b90b68291', '0x5f4a0344198196c0', '0xe5505159bfffd464']
uniform(10,20) 17.786802079682893
normal(0.5,0.15,0,1) 0.6470618504317213
negexp(2,inf) 0.5003096669662103
```

Seed 1, word 0 equals the published splitmix64(1) first output `0x910a2dec89025cc1`. This is an independent check
of the finaliser. The seed_seq_fe path has no external vector; it is checked only between Python and Rust.

## 6. VISSIM-side stream: not tried

`vissim_ref\nosig_seed1_traj.csv` is not in this worktree. Matching a VISSIM stream would also need the vehicle-input
seed-vector layout (`FUN_18001ce30`, only partly recovered) and the per-vehicle draw schedule. The vehicle takes a double
into `+0x9b8` and a raw u64 into `+0x6a8` in `SetRandomNumberGenerator`, then distribution samples come from its stream.
It would also need the desired-speed CDF sampler. None of this is reproduced. **No VISSIM stream has been matched.**

## 7. Known test conflict (not my file)

`pedestrian_validation::tests::weak_repulsion_lets_head_on_agents_overlap` pins `Overlap { i: 0, j: 1 }` to the old
seed-42 stream. With the new stream, seed 42 still overlaps, but the pair is `i: 4, j: 5` (step 42). Seed 7 gives
`Overlap { i: 0, j: 1 }`, and seed 7 also passes with STRONG repulsion. One-line fix for the pedestrian owner: change the seed or the pair.
