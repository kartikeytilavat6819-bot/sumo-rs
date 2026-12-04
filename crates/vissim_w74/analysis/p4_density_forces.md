# P4 density: adversarial read of the mean-mode force assembly, sweep, and result

Task: `%TEMP%\opencode\fix_p4c_density.md`. Decompile: `D:\ptv-re\decomp\PedestrianModel2025\functions\`
(Ghidra pseudocode, not source; line numbers below are in those `.c` files). Harness: `%TEMP%\opencode\viswalk_val\`
(outside the repo). Predecessors: `p4_pedestrian_rootcause.md`, `p4_fix_results.md`, `p4_integrator_potential.md`.

## Result in one paragraph

No default changed. The mean-mode force terms (isotropic, elliptical, fellow cap, walls, ReactToN threshold) match the
decompile term by term; the one real mismatch in them (body-contact overlap floor) is fixed but inactive at the library
defaults. The sweep shows that no single term or parameter change reproduces Viswalk's density **and** spacing. The
elliptical term alone hits density, FD max and stuck on all seeds but collapses the short-range spacing (20 % of NN
distances < 0.5 m against Viswalk's 1 %). Adding the isotropic term back raises density instead. The remaining
suspects are in the heading state (`Agent+0xd0`, `Agent+0x108` flag gate) and the walker radius (`Agent+0x30`), which
this session could not pin down. The density target is still open.

## 1. Adversarial read: the six questions

Force assembly: `ComputeForcesWithFellow` (`0x18002c8e0`), `FUN_18002ad00` (`0x18002ad00`), `CalculateDrivingForce`
(`0x18002ce40`), `Layer::GetForce` (`0x180019740`), `CalculateDistances` (`0x18002c300`).

1. **Anisotropic weight `w`: iso term only.** Binary: `w = λ + (1−λ)(1+cosφ)/2` multiplies the isotropic term
   (`0x18002c8e0.c:209–212`, `dVar15 = exp(o/B_iso)·A_iso·w`). The elliptical term has no `w`
   (`:201–206`). Rust `neighbor_force` (`pedestrian_step.rs`, `w` in the `scale(n, mag * w)` line) and `mean_force`
   (no `w`) match. The doc's earlier wording "the port multiplies the fellow sum by one weight" was wrong about the
   port; no code change.
2. **Elliptical gate and `y`.** Gate: `dVar7 = dot(−e_ij, v_i)/|v_i|`, fellow ahead iff `0 < dVar7`
   (`:136–147`, `:145`). `y = VD·(v_j − v_i)` (`:170–172`, with `P+0xb4 == 0`). Rust `mean_force`: `cos = dot(vi, −n)/|vi|`,
   `!(0 < cos)` returns zero, `y = vd·(vj − vi)`. Match. (`P+0xb4 != 0` switches the gate and `y` to the heading
   `Agent+0x60/0x68`; not ported, see §3.)
3. **ReactToN and the cap.** The fellow list is filled in `CalculateDistances` (`0x18002c300.c:119–159`); the
   `iVar2 != iVar3` test compares `Agent+0x158`, which is the agent id from the constructor (`0x180001670.c:129`), so it
   only excludes self. Fellows with `d² < threshold` are summed, where the threshold is a 128-bin histogram edge
   (`0x18002c300.c:174–294`). Rust `react_threshold` implements the same histogram; the candidate set differs (binary:
   ring search with a break rule; Rust: all fellows in the ±cutoff cell square). The cap `P+0x30` is applied to the
   magnitude of the **whole** fellow sum (`0x18002ad00.c:142–168`: body + isotropic + elliptical [+ noise]). Rust caps
   `inter`, the same sum. Match.
4. **Body contact inside the cap.** Yes: it is written to `param_8`, which is in the capped sum (`0x18002c8e0.c:121–125`;
   `0x18002ad00.c:145`). **Mismatch fixed:** the overlap uses `max(d, 0.1)` (`0x18002c8e0.c:110–111`); Rust used `d`.
   `body_contact` now floors it (test `body_contact_floors_distance_at_0_1_m`). Inactive at the defaults
   (`P+0x08 = 0`, so the cap is zero).
5. **Slot mapping.** From the reads in `ComputeForcesWithFellow`: ASocIso = `P+0xa0` (`:210`), BSocIso = `P+0xa8`
   (`:209`), ASocMean = `P+0x20` (`:202`), BSocMean = `P+0x28` (`:201`), λ = `P+0x58` (`:208`), VD = `P+0x70` (`:171`),
   cap `P+0x30` (`0x18002ad00.c:159`), ReactToN `P+0xb0` (`0x18002ad00.c:72`). Rust uses the
   same slots. **Not done:** I did not read the parameter-struct builder (`0x1800181a0`-family); these are the slots as
   the force functions read them.
6. **Sign and clamps.** Fellow forces point along `+e_ij` (from j to i), i.e. repulsive; no `max(0,·)` on any
   component. The cap scales the magnitude only (`0x18002ad00.c:159–167`). Rust: same, no clamp. Match.

Beyond the six questions, the reads that matter:

- **Walls** (`Layer::GetForce`, `0x180019740.c:151–157`): `min(P+0x38, (R − d)·P+0x40)` for `d ≤ R`, `R = Agent+0x30`,
  summed after the fellow cap (`0x18002ad00.c:168`). Rust `wall_contact`: match.
- **Elliptical term** (`0x18002c8e0.c:170–206`): `w = d'e − Y`, `b = ½·sqrt((|w|+d')² − |Y|²)` (floor 0.001),
  `f = A_mean·exp(−b/B_mean)·taper·(|w|+d')/(4b)·(ŵ + e)`. Rust `mean_force`: match term by term.
- **Integrator and goal force**: `CalculateDrivingForce` returns `(v0·e − v)/τ` with `τ = scenario P+0x68`
  (`0x18002ce40.c:242–244`); the integrator matches the port (`p4_integrator_potential.md`).

### Disagreements (Rust vs binary), with line numbers on both sides

| # | Rust (`pedestrian_step.rs`) | Binary | Status |
|---|---|---|---|
| D1 | `body_contact`: overlap used `dist` | `0x18002c8e0.c:110–111`, `max(d, 0.1)` | **fixed**, no effect at defaults |
| D2 | `step`: heading is the potential direction for every agent when walls exist | `0x18002ce40.c:63` straight line when `Agent+0x108 & 3 == 0`; ctor clears bits 0 and 1 (`0x180001670.c`, `&0xfe`, `&0xfd`), so the default is straight. Bits set only in the PT/waiting-area path (`0x1800061e0.c:83–84`) | **opt-in switch added** (`MeanForce::straight_heading`), not default: see §3 |
| D3 | anisotropy `e_i` = the direction used for heading | `0x18002c8e0.c:89–109`: `e_i` = target direction when `&3 == 0`; **`Agent+0xd0`** when `&3 != 0`. `Agent+0xd0` is written only in PT/waiting-area paths (`0x1800061e0.c:86–87`, `0x180025ff0.c:305–306`), so for a grid-steered walker it stays `(0,0)`, which gives `w = (1+λ)/2` | **open**: not ported; needs the flag state of a Viswalk walker |
| D4 | walker radius `R` = scenario value (0.264 assumed) | `Agent+0x30` is set from the ctor argument (`0x180001670.c:35`) but overwritten with `1.0` at `:110`; the real scenario writer is not found | **open**: the 0.264 is an assumption |
| D5 | `goal_force` zeroes the desired velocity within `goal_radius` (0.1 m) | `0x18002ce40.c:242–246` has no such zero; arrival is `IBehaviorAtGoal` | not changed (arrivals are removed at the sink) |
| D6 | fellows = all agents in the ±cutoff cell square | `CalculateDistances` ring search with a break rule (`0x18002c300.c:119–159`) | not changed; the threshold formula matches |
| D7 | blend weight 1, no turn limit | `0x18002ce40.c:133–137` blend `β = lVar3+0xd8`; `:155–200` turn limit gated by `Parameters+0x30` (bool), bound `+0x38` degrees | not ported; defaults not recovered |
| D8 | no heading state | `FUN_18002c0a0` (`0x18002c0a0.c`) keeps `Agent+0x60/0x68`, used only when `P+0xb4 != 0` | not ported |
| D9 | no noise | `CalculateNervousness` (`0x18002b020.c`) and its sum into the capped fellow force (`0x18002ad00.c:142–146`, `Agent+0x168 == 0`) | not ported: the constants (`G+0x18`, `G+0x20`, `G+0x78`) and the RNG (`FUN_18001e150`, `Agent+0x120`) are not recovered |

The wall term, the integrator, the potential's gradient extraction and the goal force were matched in earlier waves;
I re-checked them and found no further disagreement.

## 2. Sweep on seed 2 (binary defaults, one thing at a time)

Parameters: `ap=0, bp=10, as=0.4, bs=2.8, λ=0.176, τ=0.4, R=0.264, cutoff=3.0, ASocIso=2.72, BSocIso=0.2,
wall_stiffness=100, wall_cap=999, VD=3.0, ReactToN=8, max_interaction=10` unless the row says otherwise. Targets:
stuck 0; density 0.54–0.56 ± 0.03 (read as 0.51–0.59); FD max ≤ 0.95; speed 0.90–0.94; NN median ≈ 1.13.

| variant (seed 2) | stuck | density | FD max | speed | NN median | share NN < 0.5 |
|---|---|---|---|---|---|---|
| Viswalk | 0 | 0.561 | 0.929 | 0.903 | 1.129 | 0.011 |
| plain, HEAD default | 15 | 1.548 | 2.466 | 0.692 | 0.695 | 0.042 |
| mean, binary defaults (potential heading) | 0 | 0.844 | 1.648 | 0.811 | 0.902 | 0.008 |
| elliptical only (ISO off) | 0 | 0.528 | 0.722 | 0.940 | 0.810 | 0.208 |
| isotropic only (ASocMean off) | 0 | 0.989 | 2.249 | 0.822 | 0.761 | 0.026 |
| fellow cap off (max_interaction 1e9) | 0 | 0.735 | 1.153 | 0.822 | 0.902 | 0.006 |
| ReactToN off (1e6) | 27 | 1.095 | 2.048 | 0.656 | 0.838 | 0.006 |
| λ = 1 (no anisotropy) | 0 | 0.612 | 0.999 | 0.908 | 0.975 | 0.005 |
| straight heading (flags&3 = 0) | 29 | 0.573 | 1.254 | 0.579 | 0.824 | 0.022 |

Elliptical-only on seeds 1 and 42 (the only variant that hits density on more than one seed):

| | Viswalk s1 | ell s1 | Viswalk s42 | ell s42 |
|---|---|---|---|---|
| stuck | 0 | 0 | 0 | 0 |
| density | 0.549 | 0.513 | 0.544 | 0.500 |
| FD max | 0.886 | 0.742 | 0.884 | 0.753 |
| speed | 0.932 | 0.969 | 0.937 | 0.974 |
| NN median | 1.132 | 0.802 | 1.140 | 0.817 |
| share NN < 0.5 | 0.013 | 0.204 | 0.012 | 0.199 |

What the sweep says:
- Removing the isotropic term (ASocIso) is what brings density, FD and stuck into range. Adding it back raises density
  (0.53 → 0.84 on seed 2) even though it is a repulsion. That is the opposite of what the density gap needs, and the
  mechanism is not found. D3 (the `e_i` for anisotropy) is the first suspect, because it changes the isotropic term's
  strength for every fellow.
- Fellow cap and ReactToN go the way the doc predicted: ReactToN = ∞ makes stuck and density worse; the cap off lowers density.
- Anisotropy (λ = 0.176 vs 1) raises density by ~0.2 with the potential heading.
- Straight heading (the binary's default flag state) pins 26–29 agents per seed against the side walls and cuts speed to
  0.58–0.68. The binary does not behave that way on Viswalk's run, so walkers in this geometry must use the potential
  (flag bits set), or the binary's walls do not pin. Either way the straight line is not the answer for default
  walkers, and the potential stays.

## 3. What changed

- `pedestrian_step.rs`
  - `body_contact`: overlap floored at `max(d, 0.1)` (D1). Test `body_contact_floors_distance_at_0_1_m`
    (closed form: overlap 0.4, not 0.49).
  - `MeanForce::straight_heading: bool` (default `false` everywhere in the repo). When `true`, mean mode uses the
    straight line to the goal for the goal force and the anisotropy, as `CalculateDrivingForce` does when
    `Agent+0x108 & 3 == 0`. Test `straight_heading_ignores_the_potential`. This is the switch for D2, opt-in only.
  - The three test constructors of `MeanForce` gained the field.
- Harness (outside the repo): `rust_driver/src/main.rs` takes an optional 18th argument (`straight_heading`).
- Not changed: the default mode (`mean_force: None`) and every in-repo constructor. Mean mode did not hit the targets,
  so it is not the default (the task's gate).

## 4. Before and after, three seeds, against Viswalk

"Before" = HEAD default (plain mode, radius 0.264). The default is unchanged by this commit, so "after" for the default
row equals "before" (checked: the plain runs reproduce `p4_integrator_potential.md`: seed 2 stuck 15 / density 1.548).

| metric | Viswalk s1 / s2 / s42 | plain (HEAD, default) s1 / s2 / s42 | mean, binary defaults (opt-in) s1 / s2 / s42 | straight heading (opt-in) s1 / s2 / s42 | ell only (diagnostic) s1 / s2 / s42 |
|---|---|---|---|---|---|
| stuck at end | 0 / 0 / 0 | 0 / 15 / 0 | 52 / 0 / 0 | 27 / 29 / 26 | 0 / 0 / 0 |
| crossing density [ped/m²] | 0.549 / 0.561 / 0.544 | 1.247 / 1.548 / 1.065 | 1.678 / 0.844 / 0.679 | 0.571 / 0.573 / 0.506 | 0.513 / 0.528 / 0.500 |
| FD max [ped/m²] | 0.886 / 0.929 / 0.884 | 1.987 / 2.466 / 1.984 | 2.692 / 1.648 / 1.014 | 1.439 / 1.254 / 1.102 | 0.742 / 0.722 / 0.753 |
| mean speed, all active [m/s] | 0.932 / 0.903 / 0.937 | 0.787 / 0.692 / 0.798 | 0.608 / 0.811 / 0.868 | 0.658 / 0.579 / 0.678 | 0.969 / 0.940 / 0.974 |
| NN median [m] | 1.132 / 1.129 / 1.140 | 0.723 / 0.695 / 0.728 | 0.773 / 0.902 / 0.901 | 0.877 / 0.824 / 0.910 | 0.802 / 0.810 / 0.817 |
| share NN < 0.5 m | 0.013 / 0.011 / 0.012 | 0.036 / 0.042 / 0.041 | 0.030 / 0.008 / 0.006 | 0.031 / 0.022 / 0.020 | 0.204 / 0.208 / 0.199 |

## 5. Targets hit or missed

| target | default (plain) | mean, binary defaults | straight heading | ell only |
|---|---|---|---|---|
| stuck = 0 | seed 2 misses (15) | seeds 2, 42 hit; seed 1 misses (52) | misses all | **hits all** |
| crossing density 0.51–0.59 | misses all | misses all (seed 42 0.68 closest) | seeds 1, 2 hit (0.571, 0.573); seed 42 misses (0.506) | seeds 1, 2 hit (0.513, 0.528); seed 42 misses (0.500) |
| FD max ≤ 0.95 | misses all | misses all | misses all | **hits all** |
| speed 0.90–0.94 | misses all | seed 2 misses (0.81) | misses all | seed 2 hits (0.940); seeds 1, 42 overshoot (0.97) |
| NN median ≈ 1.13 | misses all | misses all | misses all | misses all (0.80–0.82) |

Density band read as 0.51–0.59 (the doc's 0.54–0.56 ± 0.03). Seed 42 misses in both the straight and ell-only rows
(0.506 and 0.500), just under the band.

**Not met by any variant:** NN spacing (median and share < 0.5 m), and a single setting that meets density, FD max,
speed and stuck together on all three seeds. The default is unchanged.

## 6. Open items (what would settle them)

1. **D3, the anisotropy direction.** Find the flag state (`Agent+0x108` bits 0–1) of a Viswalk walker in the binary's
   run (a debugger trace or the PT/waiting-area conditions in `0x1800061e0.c`). If `&3 != 0` with `Agent+0xd0 = 0`
   for ordinary walkers, `w` is `(1+λ)/2` everywhere; test that as one switch.
2. **D4, the radius.** Find the scenario writer of `Agent+0x30` (the ctor's `1.0` at `0x180001670.c:110` looks
   overwritten). Viswalk width 0.528 m gives 0.264 but that is an assumption.
3. **D9, noise.** Recover `G+0x18`, `G+0x20`, `G+0x78` and the RNG at `Agent+0x120` before porting.
4. **D7, blend and turn limit.** Recover `β = lVar3+0xd8` and `Parameters+0x30/+0x38` defaults.
5. The potential's update rule (`GenericModel::GetOrCreateStaticPotentialField`, unrecovered) remains a shortcut; the
   Dijkstra is a stand-in.

## Tests

`cargo test -p vissim_w74`: 260 lib tests pass (258 before, plus `body_contact_floors_distance_at_0_1_m` and
`straight_heading_ignores_the_potential`), and every integration and bin test passes.

## Commits

See the commit log for the subject line of this change.
