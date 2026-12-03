# Pedestrian model fix against the Viswalk reference

Date: 2026-12-02. Follow-up to `pedestrian_validation_real.md` (§1–5, cross scenario, 450 pedestrians, seeds 42/1/2,
PTV Vissim 2025 over COM). Same Viswalk exports, same spawn lists, same metric scripts; only the Rust step changed.

## 1. What was wrong

### Stuck agents: not a zeroed velocity, a goal direction that points into a wall

No condition in `pedestrian_step.rs` zeroes a velocity. The stuck agents still move at 0.001–0.07 m/s.
All 31 stuck agents of seed 42 were listed with their final positions:
- Every one sits against a side wall of the *perpendicular* arm, 2–9 m from the crossing centre.
- E/W-bound agents sit at x ≈ ±1.25 in the S-N arm. N-bound agents sit at y ≈ 1.2 in the E-W arm.

They are not at a "far edge". Each one is held by a force equilibrium:
- The desired direction is the straight line to a point goal at (±1000, 0) or (0, 1000), which points almost
  straight into that wall.
- The wall force balances the normal component of the goal force.
- The tangential component, ≈ 0.005·v0/τ, moves them < 1 m in 30 s.

**Mechanism fixed:** the desired direction now ignores walls only when the goal is visible. In
`route_aim`, if the straight line to the goal crosses a wall, the agent aims at the end of the first wall crossed,
extended 2·radius past it, on the side with the shorter detour. Viswalk gets this from its distance-potential
routing (the potential branch of `CalculateDrivingForce` in the decompile). The one-hop version is marked
`shortcut:`.

### Close packing: the Rust step had only one of Viswalk's two fellow forces

`ComputeForcesWithFellow` (PedestrianModel2027 decompile, 0x18002c5e0) adds three terms per fellow:
1. **The isotropic term.** Same as the Rust term, except the binary floors the distance at 0.1 m. That floor is
   now ported.
2. **A body-contact term.** Its cap `Parameters+0x08` defaults to 0, so it is off. Not ported.
3. **An elliptical, velocity-dependent "mean" term (Johansson et al. 2007, spec. II).** This is the one the Rust
   step was missing:
   - It uses `A = +0x20` (ASocMean), `B = +0x28` (BSocMean) and look-ahead `VD = +0x70`.
   - It applies only to fellows ahead of the own velocity.
   - This long-range, anticipatory term is what keeps Viswalk pedestrians apart before contact.
   - The short-range isotropic term alone, with A = 2.72 m/s², is about equal to the drive force v0/τ ≈ 2.8 m/s².
     So it balances only near d ≈ 2r, and a pair walking head-on closes to ≈ 0.45 m.

The caller (0x18002a790) does two more things:
- It uses only fellows inside the `CalculateDistances` threshold (0x18002bf80). That threshold is the ReactToN = 8
  nearest, quantised to a 128-bin histogram of d².
- It caps |fellow forces + wall forces| at `Parameters+0x30`.

Offsets were matched to Vissim names using the `Parameters::Parameters` defaults:
- tau +0x68 = 0.4, ReactToN +0xb0 = 8, iso B +0xa8 = 0.2, lambda +0x58;
- mean A/B at +0x20/+0x28, VD at +0x70;
- the side-preference angle at +0xb8 defaults to 0, so that rotation is disabled.

All of this is opt-in through the new `StepConfig::mean_force: Option<MeanForce>`. With `None`, the old step is
unchanged, apart from the wall-aware aim and the 0.1 m floor.

## 2. Parameters (no fitting)

| value | source |
|---|---|
| ASocMean 0.4, BSocMean 2.8, VD 3.0, ReactToN 8 | Viswalk walking behaviour 1, read back over COM (§2 of the reference) |
| max_interaction 10.0 | `Parameters::Parameters` library default. Not exposed over COM, so not verified for Vissim. |
| histogram cell = 1 m | assumed to be the population grid cell, which is `CalculateDistances`' `param_5` |
| everything else | unchanged from the reference main run (ap = as 2.72, bp = bs 0.2, λ 0.176, τ 0.4, r 0.25, cutoff 3.0) |

Nothing was tuned to the table. One caveat: the cutoff of 3.0 m is the reference driver's choice, and it truncates
the B = 2.8 m mean term. The binary's cutoff (`param_7`, a global) is unknown.

## 3. Before / after (same comparison as `pedestrian_validation_real.md` §5)

"before" is the reference's own Rust run (crate unmodified). "after" is the new step with the mean-force block
set. "route only" (seed 42) is the new step with `mean_force: None`, which isolates the routing change.

| metric | VW s42 | before | route only | after | VW s1 | before | after | VW s2 | before | after |
|---|---|---|---|---|---|---|---|---|---|---|
| arrived (of 450) | 357 | 321 | 350 | **354** | 368 | 328 | **353** | 347 | 314 | **337** |
| stuck at end (< 1 m in last 30 s) | 0 | 31 | 2 | **1** | 0 | 37 | **4** | 0 | 28 | **3** |
| mean speed, all active [m/s] | 0.937 | 0.765 | 0.915 | **0.907** | 0.932 | 0.728 | **0.858** | 0.903 | 0.756 | **0.823** |
| mean peds in network | 82.3 | 98.3 | 84.6 | 84.9 | 84.6 | 105.5 | 91.6 | 84.1 | 98.6 | 91.9 |
| density / speed EW arm | 0.345 / 0.956 | 0.359 / 0.880 | 0.355 / 0.923 | 0.343 / 0.951 | 0.355 / 0.948 | 0.356 / 0.888 | 0.348 / 0.947 | 0.358 / 0.907 | 0.356 / 0.870 | 0.350 / 0.905 |
| density / speed SN arm | 0.168 / 0.954 | 0.182 / 0.847 | 0.153 / 1.042 | 0.162 / 0.980 | 0.172 / 0.954 | 0.227 / 0.713 | 0.166 / 0.974 | 0.165 / 0.953 | 0.177 / 0.868 | 0.160 / 0.968 |
| density crossing [ped/m²] | 0.544 | 0.671 | 0.809 | 0.770 | 0.549 | 0.784 | **0.985** | 0.561 | 0.804 | **1.022** |
| speed crossing [m/s] | 0.897 | 0.765 | 0.672 | 0.674 | 0.900 | 0.689 | 0.563 | 0.872 | 0.661 | 0.530 |
| travel time E / W / N mean [s] | 58.4 / 55.2 / 55.8 | 62.1 / 58.4 / 51.4 | 62.9 / 59.7 / 52.2 | 60.7 / 58.9 / 56.2 | 56.7 / 57.0 / 55.7 | 61.9 / 61.8 / 51.5 | 60.0 / 61.5 / 57.2 | 56.7 / 61.6 / 55.3 | 63.1 / 67.3 / 51.2 | 65.5 / 67.5 / 58.2 |
| FD v/v0, ρ 0.4–0.6 | 0.831 | 0.688 | 0.775 | 0.816 | 0.833 | 0.714 | 0.820 | 0.794 | 0.693 | 0.774 |
| FD v/v0, ρ 0.6–0.8 (n small) | 0.789 | 0.654 | 0.709 | 0.640 | 0.775 | 0.525 | 0.636 | 0.777 | 0.587 | 0.740 |
| FD max ρ (10 s box mean) | 0.884 | 1.410 | 1.373 | 1.343 | 0.886 | 1.418 | 1.451 | 0.929 | 1.737 | 1.544 |
| NN p1 / p5 / median [m] | 0.49/0.64/1.14 | 0.41/0.51/0.85 | 0.40/0.50/0.82 | **0.47/0.59/0.96** | 0.48/0.63/1.13 | 0.42/0.51/0.84 | **0.46/0.56/0.93** | 0.49/0.63/1.13 | 0.42/0.50/0.83 | **0.47/0.55/0.93** |
| share NN < 0.5 m | 0.012 | 0.043 | 0.051 | **0.016** | 0.013 | 0.044 | **0.022** | 0.011 | 0.048 | **0.022** |
| opposing pass p5 / median [m] | 0.55/1.41 | 0.42/1.04 | 0.40/0.94 | **0.50/1.32** | 0.55/1.40 | 0.43/1.09 | **0.49/1.39** | 0.54/1.38 | 0.43/1.06 | **0.50/1.27** |
| paired TT Rust − VW, mean / median [s] | | +0.9 / +1.2 | | | | +2.1 / +1.9 | +3.0 / +2.2 | | +2.7 / +2.1 | +5.8 / +2.4 |

## 4. What changed, what did not

**Fixed:**
- **Stuck agents: 28–37 → 1–4 per run.** The routing change alone accounts for this (seed 42: 31 → 2).
- **Arrivals: −33 to −40 → −3 to −15 vs Viswalk.**
- **Mean speed: −17 to −22 % → −3 to −9 %.**
- The arm densities and speeds now match Viswalk within its seed spread, and the SN-arm over-density is gone.
- **Interpersonal distance, from the mean force** (routing alone made it slightly worse):
  - NN p5 moves from 0.50–0.51 to 0.55–0.59 m (Viswalk 0.63).
  - The share of NN < 0.5 m falls from 0.043–0.048 to 0.016–0.022 (Viswalk 0.011–0.013).
  - Opposing-pass median is 1.27–1.39 m vs Viswalk 1.38–1.41.
- The FD at ρ 0.4–0.6 is now within 0.02 of Viswalk.

**Not fixed (do not read this as parity):**
- **Crossing density got worse in seeds 1 and 2.** It is 0.99–1.02 vs 0.78–0.80 before and 0.55 in Viswalk.
  Crossing speed is 0.53–0.67 vs 0.87–0.90.
- **FD max ρ is still 1.34–1.54 vs 0.88–0.93.** The over-packing therefore remains, and it lives in the 9 m²
  crossing box.
- **Likely cause, not verified.** The agents that used to be parked in the side arms now return through the
  crossing. The one-hop waypoint also funnels them all to the same corner point, which lies inside the crossing
  box.
- **The 1–4 remaining stuck agents are a different case.** They are W-bound and N-bound walkers jammed against
  each other at the NW corner of the crossing (x ≈ −1…−1.9, y ≈ 1.1…2.3): a cross-flow deadlock. Viswalk breaks
  such deadlocks with its Noise term (1.2) and with dynamic-potential routing, and neither is ported.
- **Paired travel time got worse in seed 2** (mean +5.8 s). This sample now includes the formerly stuck agents,
  which come through late.

Next mechanisms, in order:
1. The distance-potential desired direction (replaces `route_aim`).
2. Noise for stalled agents.
3. Checking the binary's wall/obstacle force (`Agent+0x148`, computed outside the decompiled routines) against
   `wall_force`.

## 5. Code and tests

All changes are in `src/pedestrian_step.rs`:
- New: `MeanForce`, `StepConfig::mean_force`, `mean_force`, `react_threshold`, `route_aim`.
- Changed: the fellow loop in `step`, and the 0.1 m floor in `neighbor_force`.

The other config literals add `mean_force: None`. These are in `engine_api.rs`, `pedestrian_api.rs`,
`pedestrian_runtime.rs`, `pedestrian_scenario.rs`, `pedestrian_validation.rs`, `tests/engine_regression.rs`
and `bin/vissim-engine.rs`. The engine's JSON protocol has no key for the mean-force block yet (`shortcut:`).

Tests added in `pedestrian_step.rs`:
- `agent_pushed_into_side_arm_walks_back_out` is the stuck case. It fails without `route_aim`: the agent ends at
  (−1.29, 6.15), 0.25 m in 30 s.
- `route_aim_keeps_visible_goal`.
- `mean_force_matches_elliptical_closed_form`, against an independent Johansson formula to 1e-12.
- `react_threshold_is_histogram_bin_edge`.

`cargo test -p vissim_w74` passes: 232 lib tests plus all integration tests.

## 6. Reproduce

The scripts are in `%TEMP%\opencode\pedfix\`.
- `driver/` is `ped_driver2`, the reference driver plus 5 optional args: `amean bmean vd reactn maxf`.
  - Run as `ped_driver2 spawns.csv out.csv 2.72 0.2 2.72 0.2 0.176 0.4 0.25 3.0 0.4 2.8 3.0 8 10.0`.
  - Without the last 5 args it gives "route only".
- `summary.py` and `metrics.py` are unmodified copies from `%TEMP%\opencode\viswalk_val\`. Run them from
  `pedfix\` with paths relative to `..\viswalk_val\`: `summary.py` splits its arguments on `:`, so a drive letter
  breaks it.

Outputs:
- `rs_full{42,1,2}.csv` and `rs_route42.csv`.
- `table_s42.md` and `table_s12.md` (full tables).
