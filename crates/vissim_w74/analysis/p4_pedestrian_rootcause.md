# P4 root cause: stuck agents and density gap vs Viswalk (2025)

Scope: read-only on the repo and on `D:\ptv-re\decomp`. No cargo was run. The one diagnostic below is an
inline Python read of `%TEMP%\opencode\viswalk_val\rs_seed1.csv`, nothing written.

Decompile source: `D:\ptv-re\decomp\PedestrianModel2025\functions\` (the index's target sha256 matches the
installed 2025 DLL, `b9d1b623…`). Function addresses below are Ghidra's; pseudocode is not original source.

## 0. Two corrections to the framing

1. **The pinned agents are not at the far edge.** `pedestrian_validation_real.md` §4.1 says they are pinned
   against **side walls in the perpendicular arm** after being pushed through the crossing. The arms are open at
   ±30 m, so there is no wall at the far end to pin against. The ±25 m sink is a real mismatch (§2 below), but
   it does not pin anyone.
2. **The validation may predate the current `route_aim`.** `route_aim` (`pedestrian_step.rs:204-225`, called at
   `:272`) landed in commit `9236e14cf`, the same commit that added the validation doc. §4.1 describes goals
   that are "single straight-line", which `HEAD` no longer does. So the 28–37 stuck count may be stale. Rerunning
   the validation on `HEAD` is step 1 of the fix plan.

## 1. Stuck agents

### Mechanism (Rust, validated configuration)

- Goal force: `(v0·e − v)/τ`, at most about `1.1/0.4 ≈ 2.75 m/s²` when standing (`pedestrian_step.rs:101-116`).
- Wall force: `As·exp((r − d)/Bs)·cutoff(d)`, active at **every** distance up to 3 m (`:228-245`).
  With `As = 2.72`, `Bs = 0.2`, `r = 0.25`, a pedestrian whose goal points into a wall equilibrates at
  `d ≈ 0.248 m`, so it stays pinned against the wall. That is the "wall force = goal force" case in the test at
  `:528-549`.
- The validation runs with `mean_force: None`, so only this plain path is used (`:283-291`).

### What the 2025 binary does instead

- **Walls are a contact spring, not an exponential.** `Layer::GetForce` (`0x180019740`) takes the closest
  point on each segment. Force = `min(P+0x38, (R − d)·P+0x40)` only when `d ≤ R`, where `R` is `Agent+0x30`.
  Defaults: `P+0x40 = 100`, `P+0x38 = 999`. Outside `R` the force is zero. Rust `wall_force` has no such
  contact branch.
- **Direction comes from a potential field, not a straight line.** `CalculateDrivingForce` (`0x18002ce40`)
  takes the target from `Agent+0xe0`. When the agent's flag bits `&3 != 0` it uses a grid-based
  distance-potential gradient (`FUN_180024350` / `FUN_180024540`, called from there and not decompiled here),
  and it turns at most a bounded angle per step. The Rust `route_aim` is a one-hop visibility stand-in
  (`pedestrian_step.rs:200-203`, its own `shortcut:`).
- **Far end.** The integrator (`0x18002bb90`) calls the agent's `IBehaviorAtGoal` on arrival, which in Viswalk
  removes the pedestrian at the sink. `run_scenario` (`pedestrian_scenario.rs:64-81`) never removes anyone.
  Arrivals are only excluded from metrics. They stay in the population and keep interacting.

### Diagnostic (seed 1, `rs_seed1.csv`)

- Stuck = moved < 1 m in the last 30 s and still inside `|x|,|y| ≤ 25`. This finds **37**, matching §3.
- Crossing box (9 m²), mean over 10 s windows after warm-up: **0.784** with all agents, **0.724** with stuck
  agents removed. Viswalk is 0.55. Stuck agents are 118 of 1319 crossing-box occupancy samples, about 9 %.
- Max 3×3 m tile (10 s mean): **1.40** with all agents, **1.35** without stuck agents. The max is in the
  crossing tile (x∈[−1,2), y∈[−1,2)) either way.

So the stuck agents are a real but minor part of the density gap. Fixing them alone will not close it.

## 2. Density gap

### Parameter mapping is wrong in both modes

- Plain mode: `neighbor_force` (`:120-140`) uses `p.ap/p.bp = 2.72/0.2` as the isotropic term. The binary's
  isotropic term is `ASocIso = P+0xa0` and `BSocIso = P+0xa8`, so the amplitude is right by coincidence.
  `as_/bs`, which the Rust doc (`pedestrian_step.rs:41-43`) says mean `ASocMean/BSocMean`, carry ASocIso in
  the validation and drive the **wall** term. In the binary the wall term does not use them.
- Mean mode (`:292-317`) is broken. Its isotropic term still goes through `neighbor_force(p.ap, p.bp)`, so with
  the binary defaults (`P+0x08 = 0`, `P+0x10 = 10`) it is zero. `MeanForce.iso_a`, `iso_b`, `wall_stiffness`
  and `wall_cap` (`:46-53`) are **never read**; only the test (`:561`) sets them. Turning mean mode on today
  silently drops the isotropic term.

### Binary values (2025, `ComputeForcesWithFellow` `0x18002c8e0`, `CalculateDrivingForce` `0x18002ce40`)

| term | 2025 slot | value (default, or Viswalk behaviour 1 where listed) |
|---|---|---|
| isotropic amplitude | `P+0xa0` | ASocIso 2.72 (Viswalk) |
| isotropic range | `P+0xa8` | BSocIso 0.2 (Viswalk) |
| elliptical amplitude | `P+0x20` | ASocMean 0.4 (Viswalk) |
| elliptical range | `P+0x28` | BSocMean 2.8 (Viswalk) |
| anisotropy | `P+0x58` | λ 0.176 (Viswalk) |
| look-ahead | `P+0x70` | VD 3.0 (Viswalk) |
| desired relax | `P+0x68` | τ 0.4 (Viswalk) |
| ReactToN | `P+0xb0` | 8 (Viswalk) |
| body contact cap / stiffness | `P+0x08` / `P+0x10` | 0 / 10 (library default; not in the readback) |
| fellow-sum cap | `P+0x30` | 10 (default) |
| wall stiffness / cap | `P+0x40` / `P+0x38` | 100 / 999 (default) |
| per-agent radius | `Agent+0x30` | not in readback; viswalk width 0.528 m gives R ≈ 0.264 |

Element by element, the binary's fellow force is: body contact `min(cap, overlap·stiffness)` when
`overlap = (R_i+R_j) − d > 0`; isotropic `A_iso·exp(overlap/B_iso)·w`; elliptical `A_mean·exp(−b/B_mean)·…`
for fellows ahead, with `b` from `VD`-extrapolated relative velocity; all × the same cutoff taper as Rust.
`w = λ + (1−λ)(1+cos)/2`, with the heading toward the target when `flags&3 == 0` (matches Rust `e`).

### What is missing from the validated Rust run, ranked by likely effect on density

1. **The elliptical `ASocMean/BSocMean` term is absent.** The validation sets it off (`mean_force: None`).
   Amplitude 0.4 with range 2.8 m is the long-range spacing term. Rust NN median is 0.84 m vs Viswalk 1.13 m,
   and the Rust FD drops to 0.69 v/v0 at ρ 0.4–0.6 vs 0.83. This is the most likely driver. It conflicts with
   the replication in §6 of the validation doc, which found NN p5 matching with the same term absent, so it
   needs the isolation test that doc said was missing.
2. **Repulsion range is `2·cfg.radius = 0.50 m`, not the binary's `R_i+R_j`.** Viswalk's width implies about
   0.53 m. With `B = 0.2`, a 0.03 m shortfall weakens the repulsion by about 16 %. `step` ignores
   `Agent.value_0x30` entirely (`:300-306`, `:278-291`), so the per-agent radius is never used.
3. **Walls.** Rust's exponential wall term acts at all distances. The binary's contact spring acts only inside
   `R`, so Rust pushes harder but over a smaller area. This mainly affects corners and the crossing mouth. It
   is not the main density term.
4. **Caps and ReactToN go the other way.** `ReactToN = 8` and the fellow-sum cap (`max_interaction = 10`) both
   reduce the binary's repulsion in a crowd. Rust without them repels harder, so they cannot explain Rust being
   denser. Do not chase them for density.
5. **Stuck agents**: about 0.06 of the crossing-box gap (§1).

### Not a cause

- **Desired speed and τ** match the Viswalk readback (population and `τ = 0.4` are identical). Low-density speed
  agrees within 3 % in both runs.
- **The explicit 1.3·v0 speed clamp** (`:324-326`) is not in the binary's integrator. It binds only at high
  speed, so it does not affect the crossing.

### Unresolved

- Integrator `0x18002bb90` adds `dt·(*(*(param_1[1]+0x2b0)+0x40), …+0x48)` to every position. I did not
  identify that struct. If it is non-zero for the Viswalk run, Rust is missing a drift term. Check it.
- The Rust driver uses the integration `x += v·dt` after `v += F·dt`, which is semi-implicit. The binary uses
  `v' = v + a·dt; x' = x + v'·dt + ½·a·dt²` (`0x18002bb90`). The extra `½·a·dt²` is small (about 0.005·a per
  step), but it is a real difference.
- Noise (`CalculateNervousness`, `Agent+0x148`, Viswalk `Noise 1.2`) is not ported (`pedestrian_step.rs:13-15`).

## 3. Force assembly order (`0x18002ad00` vs Rust)

Binary: `F = cap(Σ fellows + noise, P+0x30) + Σ walls + driving`. Walls come **after** the cap.

Rust mean branch (`:309-315`): walls go into `inter` **before** the cap, so they are capped too. Fix this when
the mean branch is repaired.

## 4. Fix plan (ordered, smallest first)

1. **Rerun the validation on `HEAD`, no code change.** The `route_aim` commit may already have changed the
   stuck count. Use `ped_driver`/`w74ped_drv` on `spawns_seed*.csv`, then `metrics.py` and `summary.py`. Record
   stuck count and crossing density. If stuck drops to 0 and density stays above 0.65, the rest is §2.
2. **Remove agents at the sink** (`pedestrian_scenario.rs:64-81`): drop agents once they cross the ±25 m line.
   This matches Viswalk's `IBehaviorAtGoal`. It corrects "peds in network" (98 vs 82) and removes arrivals
   from the interaction. Small change.
3. **Use the per-agent radius** (`Agent.value_0x30`, set to Viswalk's R ≈ 0.264) in `neighbor_force`/`wall_force`
   instead of `cfg.radius`. Two-line change; it fixes the 0.50 vs 0.53 m range.
4. **Repair mean mode's mapping**: isotropic from `iso_a`/`iso_b`, not `ap`/`bp`; wall from
   `wall_stiffness`/`wall_cap` as a contact spring for `d ≤ R`; walls added after the fellow cap. Add the
   body-contact term from `P+0x08`/`P+0x10`. Add a test that reproduces the closed form, as the existing
   `mean_force_matches_elliptical_closed_form` does.
5. **Run the validation with mean mode on**, with Viswalk's `ASocMean = 0.4`, `BSocMean = 2.8`, `VD = 3.0`,
   `ReactToN = 8`, `max_interaction = 10`. Compare crossing density and NN. This tests item 1 of §2
   directly, which the validation doc left open.
6. **Replace `route_aim` with the 2025 distance potential** (`CalculateDrivingForce`, `FUN_180024350` /
   `FUN_180024540`). This is the real stuck fix. `route_aim` is a shortcut.
7. Integrator: `x += v'·dt + ½·a·dt²` and remove the 1.3·v0 clamp, if the validation still shows a gap after
   steps 1–6. Port noise last.

**How to confirm each step:** rerun `ped_driver spawns.csv frames.csv ap bp as bs lambda tau radius cutoff`
(or `w74ped_drv`), then `metrics.py`/`summary.py`, then the stuck-excluded density diagnostic in §1.
Targets: stuck 0, crossing density within the seed-to-seed spread of Viswalk (0.54–0.56 ± ~0.03), and
FD max at or below 0.95 ped/m².

## 5. Confidence

- **High**: the wall term differs (exponential vs contact spring); mean mode drops the isotropic term; `iso_a`,
  `iso_b`, `wall_stiffness`, `wall_cap` are dead code; no sink removal; the integrator has the extra
  `½·a·dt²`; walls are capped in the mean branch.
- **Medium**: the elliptical term is the main density driver (magnitudes are consistent, but there is no
  isolation run).
- **Low**: that the stuck agents still occur on `HEAD`. They are side-wall pins per §4.1, not far-edge pile-ups,
  and `route_aim` may already have fixed them. Step 1 settles it.
