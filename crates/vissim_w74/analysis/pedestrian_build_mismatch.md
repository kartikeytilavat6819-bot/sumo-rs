# PedestrianModel.dll: installed 2025 build vs the 2027 build the port used

## Builds

| build | path | bytes | sha256 |
|---|---|---|---|
| installed (Vissim 2025) | `C:\Program Files\PTV Vision\PTV Vissim 2025\Exe\PedestrianModel.dll` (copied to `D:\ptv-re\bin\PedestrianModel2025.dll`) | 284672 | `b9d1b62306f873566c5c18be2623e1dc52fc157aab2d4a69699666d67d50866b` |
| previously decompiled | `D:\ptv-re\bin\PedestrianModel2027.dll` | 299520 | `3d90d1214e1d188be86936d8f8c63276d57ae4fa2772465c15661d536044a01a` |

The installed build has now been decompiled with Ghidra 12.1.4 through `rea decompile-all`, with the same
layout as the 2027 export: `D:\ptv-re\decomp\PedestrianModel2025\` (800 functions written, 131 external,
0 failed). The 2027 export has 810 functions. Both builds carry PDB names. The 2025 PDB path is
`C:\Build\Vision\VISSIM250\...\world.cpp`.

The match table, per-function diffs and scripts are in `D:\ptv-re\decomp\PedestrianModel2025_vs_2027\`
(`match.tsv`, `*.diff`, `sem.txt`, `ped_diff.py`, `sem.py`).

## Method

1. Named functions were matched by PDB name. Overloads were paired by best similarity.
2. Bodies were normalized: comments (the per-build RVA/ordinal header) were stripped, and `FUN_/DAT_/LAB_/PTR_`
   addresses and `0x18xxxxxxx` were replaced with placeholders.
3. For every function whose text still differed, these were compared: its float literals, `+ 0xNN` struct
   offsets, named callees, and if/loop/compare counts (`sem.py`).
4. The whole pedestrian step path was then read by hand in both builds. Unnamed functions were paired through
   their callers: `World::PerformSingleTimeStep` lambdas → per-agent driver → force assembly →
   `ComputeForcesWithFellow` / `CalculateDrivingForce` / `Layer::GetForce` / `CalculateDistances` → integrator →
   heading update.
5. Where the pseudocode disagreed, the raw bytes were checked (`Agent::SetSize`).

## Counts

| | count |
|---|---|
| named, text identical after normalization | 134 |
| named, text differs | 79 |
| of those, no change in constants, offsets, callees or branch shape | 25 |
| named, only in 2025 | 17 (16 CRT/EH helpers and thunks + `VissimInterface::SetWalkingAttractivenessMap`) |
| named, only in 2027 | 14 (5 imports/thunks, `_Init_thread_footer`, 8 obstacle/geometry functions, see D4) |
| unnamed 2025 functions with a byte-identical normalized body in 2027 | 181 of 570 |

Most of the 79 "differs" come from register allocation, inlining, loop unrolling or field relocation.
For example, `VissimInterface` members moved by +0x20, and `AppliedActivity::~AppliedActivity` is called
directly in 2027 but through the vtable in 2025. Ghidra also drops arguments inconsistently: 2025 `Agent::SetSize`
decompiles to `FUN_180001390(this, …)` with no `(a+b)*0.25`, but its bytes are identical to 2027 and both
constants are 0.25.

## Functions that matter: verdict per function

| function (2025 / 2027) | verdict |
|---|---|
| `Agent::GetAp/GetBp/GetAs/GetBs/GetLambda`, `Agent::AssignParameters`, `World::GetSocialForceCutoff`, `AgentPopulation::IterateNeighbors`, `AgentPopulation::AgentPopulation` (everything `pedestrian.rs` / `pedestrian_population.rs` cite) | **identical** |
| `AgentPopulation::CreateAgent` 0x180003a70 / 0x180003cf0 | same: `v0 = clamp(N·0.7140741917751113 + 1.34, 0.67, 2.01)` (2025 spells the factor `sqrt(0.5099)`) |
| `AgentPopulation::AddAgent` | same (grid-cell clamp and bucket insert) |
| `ComputeForcesWithFellow` 0x18002c8e0 / 0x18002c5e0 | **same semantics**: cutoff fade `(L-d)/(0.1L)` above `0.9L`; distance floor 0.1; contact `min(Ap, overlap·Bp)·n`; side-step rotation by `+0xb8` when `cos > +0xc0`; elliptical term `As·exp(-b/Bs)`, `b` floored at `sqrt(0.001)`; isotropic term `P[+0xa0]·exp(overlap/P[+0xa8])·(λ + (1-λ)(1-cosφ)/2)`. Only FP difference: isotropic product `(s·fade)·n` (2025) vs `(fade·n)·s` (2027), last-bit only |
| `CalculateDrivingForce` 0x18002ce40 / 0x18002cb20 | **same**: τ = 0.8 when `Agent+0x168` (wall-facing) else `P+0x68`; max-turn clamp `P+0x38`°; `(v0·e − v)/τ`. 2025 calls sin/cos twice, but the values are the same. FP order `(v0e−v)·(1/τ)` vs `(1/τ)·(…)` is commutative, so the results are exact |
| per-agent force assembly 0x18002ad00 / 0x18002a790 | **same**: `|contact + social + noise(+0x148)|` capped at `P+0x30`, then wall + driving force added outside the cap. Sum order: 2025 `cap + wall + drive`, 2027 `drive + cap + wall` (last-bit) |
| per-agent driver 0x18002bae0 / 0x18002b790, wall-facing check 0x180021590 / 0x180020c20 | same: when facing a wall (cos ≥ 0.7 inside the obstacle range), `v0 ← v0·0.25` and τ = 0.8 |
| integrator 0x18002bb90 / 0x18002b840 | **same**: `v += a·dt`; `x += ½a·dt² + v_new·dt + dt·drift(G+0x40/0x48)`; **no speed clamp**. Sum order differs (last-bit) |
| heading update 0x18002c0a0 / 0x18002bd30 | same (0.96 cap, 0.25/0.75 blend, 0.85/0.15 when dwelling) |
| `CalculateNervousness` | same (noise every `G+0x20 / 2` steps, uniform[-1,1]·`P+0x78`·nervousness) |
| `CalculateDistances` (neighbour list) 0x18002c300 / 0x18002bf80 | same constants (`0.0078125`, `5.662511103741872 = 4√2`, `DBL_MAX`) and Moore-ring expansion until `ReactToN`. Diffs are inverted branches, inlined vector growth and a 4× unrolled loop. **Not proven line-by-line** |
| `World::Iterate` (inlined in 2025 `VissimInterface::Iterate`, `FUN_18002b550` in 2027) | same sub-step loop (`SimTime` until target; lambda_1 forces, lambda_2 integrate) |
| `GoalPolygon::isInsideGoal`, `Goal::IsInsideGoal`, `ChooseWaitingPositionForAgentsActiveGoal`, `QueueWaitingPositionCalculator::*`, `UpdateActiveList`, behaviour-at-goal 0x180001a00 / 0x180001c40 | same semantics (codegen / offset noise only) |

## Real differences (installed 2025 ≠ 2027)

**D1. `Layer::GetForce` (wall force), 0x180019740 / 0x180019150.** Each wall gives the same per-wall force in
both builds: `min((r−d)·P[+0x40], P[+0x38])` when `d ≤ r`, plus the obstacle profile
`strength·clamp(1 − d/range, 0, 1)`, along the normal. The builds differ in how they combine walls:
- 2025: returns the **vector sum** over all walls in the agent's cell.
- 2027: sums the walls, then **rescales to unit(sum) × the largest single-wall magnitude**. It also records the
  minimum wall distance at result+0x10 instead of +0x18 and drops the nearest-wall pointer.

Effect: in corners and in narrow passages, 2027 pushes with the strength of one wall where 2025 pushes with
the sum. When two opposing walls nearly cancel, 2027 blows the small residual up to the full magnitude.

**D2. `Activity::GetDistanceToDestination`, 0x180002460 / 0x1800026e0.** 2027 first queries a potential field
held at `Activity+0x28` and only falls back to `+0x40` when that field is null. 2025 has no `+0x28` path. This
fits the 2027-only `CQueuePotentialField`/waiting-point plumbing.

**D3. Struct layout and API.** `AppliedActivity` is non-virtual in 2027 (direct dtor), which changes
`Agent::Agent`, `Agent::~Agent`, `Agent::ApplyActivity`, `AgentPopulation::AddAgent/RemoveAgent`.
`VissimInterface` fields moved by 0x20. `VissimInterface::SetWalkingAttractivenessMap` exists only in 2025.
None of these changes force or arrival arithmetic.

**D4. 2027-only obstacle infrastructure:** `World::Initialize`, `World::GetDefaultLayer`, `Layer::AddObstacle`,
`ObstacleWithDistance::ObstacleWithDistance`,
`CGridMetric::ForEachCellWithCenterWithinChebyshevDistanceToObstacle`,
`WalkableGroundParameters::WalkableGroundParameters` (×2) and `CConstantGeometry::CConstantGeometry`. These
change how walls are registered into the per-cell lists that `Layer::GetForce` reads. They don't change the
per-wall formula.

**D5. Floating-point association** in four places: isotropic product, force assembly, integrator, heading blend.
Each changes only the last bit, but a bit-exact port must follow the **2025** order.

Total: 2 functions with real semantic differences (D1, D2), 8 functions added in 2027 (D4) plus 1 removed (D3),
layout-only changes in about 10 functions, and FP-order-only changes in 4.

## Would the 2027 code produce the measured symptoms?

The symptoms are density 1.41–1.74 ped/m² vs Viswalk 0.88–0.93, 28–37 pedestrians stuck forever, and mean
speed 0.73–0.76 vs 0.90–0.94 m/s.

**No.** Two separate reasons:

1. **The Rust step was never ported from the 2027 step.** `src/pedestrian_step.rs` states it is "the textbook
   Helbing social-force model". The only items it takes from the binary are things that are **identical in both
   builds**: the A/B/λ getters, `GetSocialForceCutoff`, the population grid, and the elliptical-force formula.
   D1 (wall aggregation) and D2 (potential-field distance) are not used anywhere in the Rust code. The Rust code
   sums walls, which is the 2025 behaviour, not 2027.
2. Even if they had been ported, neither difference fits the symptoms:
   - D1 only changes wall forces when several walls overlap a cell. It cannot raise density in open areas by
     about 70%, and it doesn't slow free walking.
   - D2 only affects queue/waiting-point goals. It cannot produce "stuck forever" in ordinary routing.
   - D5 is last-bit noise.

What differs between the Rust step and **both** builds, read from the decompiles above (not tested here):

| binary (2025 = 2027) | Rust `pedestrian_step.rs` | symptom it fits |
|---|---|---|
| Body contact `min(Ap, (rᵢ+rⱼ−d)·Bp)·n` (Ap/Bp are a capped linear contact force) | no contact force. Ap/Bp are used as A/B of an **exponential** isotropic term | over-packing (nothing resists overlap) |
| isotropic term uses `P+0xa0` / `P+0xa8`, `exp((rᵢ+rⱼ−max(d,0.1))/B)` | `Ap·exp((2r−max(d,0.1))/Bp)` | wrong magnitude/range → packing |
| wall force = capped linear contact only inside `r`, plus obstacle profile; added **after** the `P+0x30` cap | `As·exp((r−d)/Bs)·cutoff`, added **inside** the cap | pinning against walls in crowds |
| no speed clamp; wall-facing → `v0·0.25`, τ = 0.8 | `|v| ≤ 1.3·v0`, τ from config | speed |
| direction from potential fields; arrival via `GoalPolygon::isInsideGoal` + `IBehaviorAtGoal` | straight line to `goal` / `route_aim`; arrival within `goal_radius` 0.1 m | stuck forever |
| `x += ½a·dt² + v_new·dt` | `x += v·dt` | minor |

Conclusion: the build mismatch is real but **does not explain** the pedestrian divergence. The forces, contact,
integrator and arrival code that determine density, speed and arrival are the same in both builds. The
divergence comes from the Rust step not being a port of either build. The table above lists where to start;
the 2025 functions to port from are the 2025 addresses listed in the verdict table.
