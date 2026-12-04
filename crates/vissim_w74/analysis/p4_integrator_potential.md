# P4 follow-up: integrator (root-cause §4 step 7) and distance potential (§4 step 6)

Scope: the two steps of `p4_pedestrian_rootcause.md` §4 that `p4_fix_results.md` left open. Decompile source:
`D:\ptv-re\decomp\PedestrianModel2025\functions\` (file:line below are line numbers in those `.c` files; Ghidra
pseudocode, not original source). Validation harness: `%TEMP%\opencode\viswalk_val\` (outside the repo).

## Result in one paragraph

Step A (integrator) is implemented and committed: `x += v' dt + F dt²/2` with `v' = v + F dt`, and the 1.3·v0
speed clamp is removed because the binary has none. Step B (distance potential) replaces `route_aim` with a
grid potential and binary-style direction extraction. Step B is a shortcut in its propagation rule (the binary's
potential update was not recovered), and it stops the stuck-agent pins on 2 of 3 seeds, but it does **not** hit
the density, FD-max or speed targets. Those gaps are reported below with numbers; step B's commit can be dropped
without touching step A.

## Step A: integrator

What the binary does (`0x18002bb90`, `functions/0x18002bb90.c`):
- Gate: the whole update is skipped when `param_2[0x16][9]` or `[10]` is non-zero (line 26). Not ported: the Rust
  population has no such flags, so every agent is integrated.
- `v' = v + F·dt` (lines 30–35, velocity written at line 37).
- `x' = x + v'·dt + ½·F·dt²` (line 36 `dVar5 = dt²·0.5`, line 40 for x, line 41 for y).
- Then `FUN_18002c0a0` (line 44) runs. Its only ratio cap, `0.96` at `0x18002c0a0.c:61`, is a heading blend
  weight, not a velocity clamp. It is not ported (already noted in the module doc).
- No speed clamp: `CalculateDrivingForce` (`0x18002ce40`) and the integrator have none. The 1.3·v0 clamp in the
  port was Helbing's, not the binary's. Removed, with `check_speed_clamp` and its `Violation::SpeedExceeded`
  invariant (the invariant only existed to check that clamp).

Drift term, left out (shortcut, per the task):
- Line 40–41 adds `dt·G+0x40` and `dt·G+0x48`, where `G = *(param_1[1]+0x2b0)`.
- `World::World` stores its `GlobalParameters` at `World+0x2b0` (`0x18002b160.c:68`), so `G` is the
  scenario's GlobalParameters. The writer of G+0x40/+0x48 was not found, so the value for a Viswalk run is not
  established. Left out. `pedestrian_build_mismatch.md` line 59 records the same term.

Commit: `88075894d`, "Use binary integrator x += F dt^2/2 and drop the 1.3 v0 speed clamp".

## Step B: distance potential

Binary direction (`CalculateDrivingForce`, `functions/0x18002ce40.c`):
- Flags `&3 == 0`: straight line to the target (line 63). Port: used when the scenario has no walls.
- Otherwise a grid gradient is used (lines 111–131): the centre cell's bit in the walkable mask (`lVar4+0xd0`)
  selects `FUN_180024350` (bit set, line 124) or `FUN_180024540` (bit clear, line 120).
- The gradient is accepted only when `0.25 < |g|²` (line 131). Otherwise the old heading is kept (the binary
  does not fall back to the straight line).
- Blend with the old heading using weight `lVar3+0xd8` (lines 132–137), and a turn limit under
  `Parameters+0x30` with the bound at `Parameters+0x38` in degrees (lines 155–200). Neither value's default was
  recovered (see gaps).
- Desired-speed relaxation `τ = Parameters+0x68`, or `0.8` when the agent flag `0x168` is set (lines 237–240).

Gradient extraction (recovered):
- `FUN_180024350` (`functions/0x180024350.c`, 4-neighbour): central difference where both neighbours are walkable
  (`dL − dR`, `dD − dU`); one-sided `2(d0 − dR)` / `2(dL − d0)` where one is not; zero when no neighbour is
  walkable (lines 42–83).
- `FUN_180024540` (`functions/0x180024540.c`, blocked centre): the descent step to the lowest walkable neighbour
  among 8 in the order N, NE, E, SE, S, SW, W, NW (lines 40–103; the switch at 110 maps the index to the unit
  step).
- Lookup `FUN_180022a40` (`functions/0x180022a40.c`): its Ghidra output is incomplete (it reads a tile table with
  `×0.125` indexing and returns void). The return value was not recovered, so the stored value's units are
  inferred (cell units, see below).

Where the potential comes from:
- It is model-owned, not per pedestrian: `GenericModel::GetOrCreateStaticPotentialField` (`0x180011410`),
  `CStaticPotentialField::SavePotential` (`0x180023330`), `SaveDesiredDirectionGrid` / `CalculateDesiredDirectionGrid`
  (`0x1800233a0` and its copies `0x1800250b0`, `0x180025360`). `Activity::GetStaticPotential` (`0x180002390`) hands
  it to the agent.
- Its update rule (how distances are propagated from the goal) was **not recovered**. The index's
  `PotentialField::UpdateField` entries do not match their file contents (for example `0x180025ff0.c` is
  `VissimInterface::PerformInitializationOfAgentWalkingOnPTOrElevatorWaitingArea`), so they could not be used.

So the task's fallback applies: the grid is network-owned and the two functions only read it. Implemented as the
smallest equivalent (`DistancePotential` in `pedestrian_step.rs`):
- Grid: 0.5 m cells over the wall bounding box plus 1 m. Blocked: a cell centre closer than `max(radius, 0.5 m)`
  to any wall, so each wall band is at least two cells thick.
- Goal: the free cells within one cell of the free cell nearest the goal (goal clamped onto the grid when it
  lies outside). A region, not a point: with one seed cell the field is exactly symmetric about the seed's row,
  and agents on that row get no lateral gradient.
- Distance: Dijkstra over 16 moves (8 neighbours + knight moves), cost = Euclidean length (integer units of 1/1000
  cell). Recomputed each `step` call for each distinct goal (no cache).
- Direction: the extraction above, blend weight 1 (the new direction is the gradient itself), accepted when
  `|g|² > 0.25` cells², otherwise the straight line to the goal. Out of the grid: the straight line.

Shortcuts, each carries a `shortcut:` comment in `pedestrian_step.rs`:
1. Propagation rule (the binary's update is unrecovered): 16-move Euclidean Dijkstra.
2. Grid resolution (0.5 m) and the 2-cell wall band: not recovered.
3. Blend weight and turn limit: not recovered, so the new direction is the gradient with no turn bound.
4. Straight line when the gradient is short or the agent is outside the grid (binary: keep the old heading).
5. Tie-breaks in the minimum search (binary: `thunk_FUN_18002f810`, not inspected).

Lattice effect found while validating, and why the move set is 16 and not 8:
- With 8 neighbours (diagonal cost √2), the distance grows at a constant 0.41 per metre of lateral offset. In the
  validation this pulled every agent in the east arm onto the centre line, and about 57 agents jammed there
  (`stuck 35/45/28` in the first run). The 16-move version halves the pull (residual 0.24 per cell, the
  `√(a²+1) − a` term for a knight move). That residual is a lattice artifact that a Euclidean propagation (fast
  marching) would remove. It is not removed here. `potential_lattice_pull_in_a_corridor_is_bounded` pins it.

Commit: step B is the second commit (see the commit log).

## Metrics (plain mode, seeds 1 / 2 / 42)

Parameters (all runs): `ap = as = 2.72`, `bp = bs = 0.2`, `λ = 0.176`, `τ = 0.4`, `radius = 0.264`, `cutoff = 3.0`,
mean mode off. Note: `p4_fix_results.md` used `radius = 0.25` for its baseline, so its baseline numbers differ.
Here the baseline is re-run at HEAD (`89fea363f`) with `radius = 0.264`.

| metric | baseline (HEAD) | after A | after A+B | Viswalk |
|---|---|---|---|---|
| stuck at end (<1 m in last 30 s) | 12 / 23 / 0 | 8 / 5 / 0 | **0 / 15 / 0** | 0 / 0 / 0 |
| peds arrived (of 450) | 335 / 293 / 348 | 336 / 328 / 344 | 345 / 309 / 348 | 368 / 347 / 357 |
| mean speed, all active [m/s] | 0.801 / 0.731 / 0.890 | 0.829 / 0.820 / 0.857 | 0.787 / 0.692 / 0.798 | 0.932 / 0.903 / 0.937 |
| density crossing [ped/m²] | 1.443 / 1.536 / 0.895 | 1.205 / 1.064 / 1.120 | 1.247 / 1.548 / 1.065 | 0.549 / 0.561 / 0.544 |
| max density crossing [ped/m²] | 2.778 / 3.000 / 1.778 | 2.778 / 2.778 / 2.111 | 2.333 / 2.778 / 2.222 | 1.444 / 1.556 / 1.444 |
| FD max ρ, 10 s box [ped/m²] | 2.474 / 2.684 / 1.418 | 2.460 / 2.549 / 1.610 | 1.987 / 2.466 / 1.984 | 0.886 / 0.929 / 0.884 |
| density EW arm [ped/m²] | 0.352 / 0.323 / 0.367 | — | 0.415 / 0.401 / 0.415 | 0.355 / 0.358 / 0.345 |
| NN distance median [m] | 0.780 / 0.761 / 0.825 | 0.803 / 0.815 / 0.807 | 0.723 / 0.695 / 0.728 | 1.132 / 1.129 / 1.140 |
| mean peds in network | 97.1 / 98.5 / 87.6 | — | 100.4 / 107.5 / 97.3 | 84.6 / 84.1 / 82.3 |

Targets (root-cause §4):

| target | after A+B | hit? |
|---|---|---|
| stuck = 0 | 0 / 15 / 0 | seeds 1 and 42 only |
| crossing density 0.54–0.56 ± 0.03 | 1.25 / 1.55 / 1.07 | no |
| FD max ≤ 0.95 ped/m² | 1.99 / 2.47 / 1.98 | no |
| mean speed 0.90–0.94 m/s | 0.79 / 0.69 / 0.80 | no |

## Residual gap (what is still wrong)

- **Density is not closed, and step B does not close it.** Crossing density is still 1.1–1.5 ped/m² against 0.55.
  The root-cause §2 ranking puts the elliptical `ASocMean/BSocMean` fellow term first. It is off in plain mode, and
  mean mode is kept off by the task (it regressed density in `p4_fix_results.md`). So the largest documented term
  is still missing. This is the expected residual, not a result of the potential.
- **The potential sends more agents into the east-west arm.** EW density rises from 0.35 to 0.41 against Viswalk's
  0.35. Route choice differs from Viswalk. This may be the lattice pull (a constant ~13° toward the arm's axis)
  plus the coarse 0.5 m grid. It is not established which; a finer grid or a Euclidean propagation would settle it.
- **Speed is lower.** Mean speed of active agents is 0.69–0.80 against Viswalk's 0.90–0.94, and more agents are
  still in the network (100 against 85). This matches the density and the slower EW arm, not a clamp or integrator
  effect (step A alone raised speed to 0.82–0.86 on seeds 2 and 42).
- **Seed 2 keeps 15 stuck.** Not analysed further; it is the seed with the highest crossing density.
- **Not recovered, so not ported:** the drift term G+0x40/+0x48, the potential's update rule, the blend weight
  `lVar3+0xd8`, the turn limit (`Parameters+0x30/+0x38`), the heading blend in `0x18002c0a0`, the walkable-mask
  flag gate (`param_2[0x16][9/10]`), and noise (`CalculateNervousness`).

## Tests

- `integrator_adds_half_a_dt_squared` (pedestrian_step.rs): two-step hand-computed case, `x = 0.0402`, then
  `0.09916`.
- `potential_gradient_bends_around_a_wall`: one wall between agent and goal; the gradient bends around the wall's
  end, and following the field never crosses the wall.
- `potential_lattice_pull_in_a_corridor_is_bounded`: the 16-move residual, pinned at 0.3.
- `agent_pushed_into_side_arm_walks_back_out`: now checks the potential points back out of the arm.
- `no_speed_clamp_when_goal_force_is_huge`: the binary's unclamped speed (134 m/s with τ = 0.001).
- `cargo test -p vissim_w74`: 258 lib tests plus all integration and bin tests pass (333 in total).

## Commits

- `88075894d` integrator and clamp removal (step A).
- Step B: distance potential, this document (second commit).
