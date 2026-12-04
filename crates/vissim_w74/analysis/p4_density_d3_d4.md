# P4 density: D3 (anisotropy direction), D4 (walker radius), interpenetration, default decision

Task: `%TEMP%\opencode\fix_p4d_d3_d4.md`. Continues `p4_density_forces.md`. Decompile: `D:\ptv-re\decomp\PedestrianModel2025\functions\`
(Ghidra pseudocode; line numbers are in those `.c` files). Harness (outside the repo): `%TEMP%\opencode\viswalk_val\`.

## Result in one paragraph

The default is unchanged. D3 is the one lead the decompile and the measurement agree on: the port feeds the potential heading into the
isotropic anisotropy weight `w`, but the binary feeds `Agent+0xd0`, which is zero for the walkers the Viswalk run
would use if their flag bits are `&3 != 0`. Setting that direction to zero (`MeanForce::zero_anisotropy_dir`, opt-in) brings density,
FD max and stuck onto the Viswalk targets on all three seeds, and removes the interpenetration that the elliptical-only
variant had (NN share below 0.5 m: 1.3–1.5 % against Viswalk's 1.1–1.3 %). It still misses the NN median (0.90–0.92 m
against 1.13 m, about 20 % low), so it fails the task's default gate and is not shipped as default. D4 is resolved by the
decompile to a host-supplied value (no writer in the corpus gives 0.264 or 0.528). The radius-0.528 test jams the crowd under the
current dynamics, so 0.264 stays. The body-contact cap is zero at the library defaults, and the Viswalk inputs do not set it;
this is not the interpenetration cause. Both isotropic inputs match their parameter slots.

## 1. D3: anisotropy direction, `Agent+0x108` and `Agent+0xd0`

### What the decompile fixes

- **Constructor clears the bits** (`0x180001670.c:99,116,117,132`): `Agent+0x108 &= ~4`, `&= ~1`, `&= ~2`, `&= ~4`. So bits 0
  and 1 are zero after construction.
- **Creation sets bit 0 from the template** (`0x180003a70.c:51`): `flags = ((flags ^ tmpl[0x10]) & 1) ^ flags`, which equals
  bit 0 of `AgentTemplate+0x10`. Bit 1 is never set at creation. The template writer is not in the corpus (`AgentTemplate`
  appears only in `0x180003a70.c` and `0x180026bd0.c`), so this bit is host-supplied.
- **Runtime writers of bit 0 and bit 1:**
  - `AppliedActivity` ctor (`0x1800024e0.c:48`): bit 0 := activity flags `(*plVar3+0x118) && (*plVar3+0x78)`. When bit 0 is
    clear it also writes `Agent+0xd0 = plVar3[10]`, `+0xd8`, `+0xe0`, `+0xe8` (`:53-61`).
  - `FUN_1800061e0` (`0x1800061e0.c:77`): sets bit 1 in a PT/waiting-area branch (requires station flags `+0x48`, `+0x50`).
    `:83` clears bit 1 and writes `Agent+0xd0 = Agent+0xe0` (`:86-87`). `:108` sets bit 0.
  - `0x18001d3b0.c:239-245`: for every agent of an activity whose bit 0 is clear, `Agent+0xd0` and `Agent+0xe0` are set to
    the activity point.
- **The anisotropy gate** (`0x18002c8e0.c:89-108`): if `flags & 3 == 0`, `e_i` is the normalised direction to the target
  (`Agent+0xe0`). Otherwise `e_i` is the **raw** vector stored at `Agent+0xd0` (no normalisation; `:108` loads 16 bytes
  from `param_1+0x1a`, i.e. `Agent+0xd0`).
- **The goal force gate** (`0x18002ce40.c:63`): `flags & 3 == 0` → straight line to `Agent+0xe0`. Otherwise the potential
  (`FUN_180024350` / `FUN_180024540`, not decompiled here).

### What this means for an ordinary walker

For a walker created with template bit 0 = `b` and no activity:
- `b = 0` → `flags & 3 == 0`: straight-line goal force and `e_i` = straight direction. This is the Rust `straight_heading`
  path (opt-in, existing).
- `b = 1` → `flags & 3 != 0`: potential goal force (the Rust default), and `e_i` = `Agent+0xd0`. Nothing in the corpus
  writes `Agent+0xd0` for such a walker unless it is on an activity (`0x18001d3b0.c:241`) or in a PT/waiting-area branch
  (`0x1800061e0.c:86`). In an open crossing `Agent+0xd0` stays `(0, 0)`, so `w = (1 + lambda)/2` for every fellow.

So the port's default (potential heading feeding `e_i`) is the wrong source for `e_i`, if `b = 1`. Which of the two cases a Viswalk
walker is cannot be read from the corpus (it depends on the host's `AgentTemplate+0x10`). This is the "cannot be known without a
runtime trace" case the task allows for. The measurement below is the test.

### Measurement: anisotropy direction zero (3 seeds)

Mean mode with binary defaults (`ap=0, bp=10, as=0.4, bs=2.8, lambda=0.176, tau=0.4, cutoff=3.0, ASocIso=2.72, BSocIso=0.2,
wall_stiffness=100, wall_cap=999, VD=3, ReactToN=8, max_interaction=10`); `R = 0.264` unless stated. `zero` = `zero_anisotropy_dir`.

| metric | Viswalk s1 / s2 / s42 | base (potential e_i) s1 / s2 / s42 | **zero** s1 / s2 / s42 |
|---|---|---|---|
| stuck at end | 0 / 0 / 0 | 52 / 0 / 0 | **0 / 0 / 0** |
| crossing density [ped/m²] (target 0.51–0.59) | 0.549 / 0.561 / 0.544 | 1.678 / 0.844 / 0.679 | **0.573 / 0.577 / 0.535** |
| FD max [ped/m²] (target ≤ 0.95) | 0.886 / 0.929 / 0.884 | 2.692 / 1.648 / 1.014 | **0.849 / 0.887 / 0.800** |
| mean speed, all active [m/s] (target 0.90–0.94) | 0.932 / 0.903 / 0.937 | 0.608 / 0.811 / 0.868 | 0.957 / 0.921 / 0.965 |
| NN median [m] (target ≈ 1.13, ±15 %) | 1.132 / 1.129 / 1.140 | 0.773 / 0.902 / 0.901 | **0.918 / 0.910 / 0.895** |
| share NN < 0.5 m | 0.013 / 0.011 / 0.012 | 0.030 / 0.008 / 0.006 | **0.015 / 0.014 / 0.013** |
| NN p5 [m] | 0.629 / 0.632 / 0.639 | 0.516 / 0.598 / 0.632 | **0.625 / 0.619 / 0.631** |
| peds arrived | 368 / 347 / 357 | 266 / 340 / 348 | 368 / 349 / 361 |

The zero variant hits density, FD max and stuck on all seeds and matches the spacing tail (p5, share < 0.5 m). It misses the NN median by 19–21 % and overshoots speed slightly on seeds 1 and 42. The NN median gap is the residual.

Unit test: `zero_anisotropy_dir_gives_half_plus_lambda_weight` (`pedestrian_step.rs`) pins `w = 1` without the switch and
`w = (1 + lambda)/2` with it, on a case where the heading is along +x and the fellow is ahead.

## 2. D4: walker radius, `Agent+0x30`

### What the decompile fixes

- The constructor writes `Agent+0x30 = 1.0` (`0x180001670.c:110`), but that is not the scenario value.
- `AgentPopulation::CreateAgent` (`0x180003a70.c:37-41`) constructs with `1.0`, then sets
  `Agent+0x30 = FUN_180001390(rng)`, where the mean is the double passed in: `CreateAgent(..., param_3, ...)` from
  `VissimInterface::CreateAgentByPedestrianTypeNo` (`0x180026bd0.c:37-41`, `param_3`). The only caller of that function is the
  host's exported API; it is not in the corpus.
- `FUN_180001390` (`0x180001390.c:26-34`): `v = mean + N(0,1)·sqrt(0x3f0a36e2eb1c432d)`, with `sqrt(5e-5) ≈ 0.00707`, clamped to
  `mean ± 0.00015`. So the radius is the host-supplied mean, with ±0.15 mm jitter.
- `Agent::SetSize` (`0x180001e90.c:21-22`) writes the same way.

So `Agent+0x30` = the host's value. The corpus does not contain it. The harness's 0.264 (= "Viswalk width 0.528 / 2")
is an assumption: the Viswalk `.inpx` has no width attribute (`pedestrianType` carries only `widVar`, `lenVar`, `hgtVar`), and
the harness comment's source for 0.528 could not be traced.

### Measurement: radius 0.528 (3 seeds)

| metric | Viswalk s1 / s2 / s42 | base R=0.264 s1 / s2 / s42 | **R=0.528** s1 / s2 / s42 | zero + R=0.528 s1 / s2 / s42 |
|---|---|---|---|---|
| stuck at end | 0 / 0 / 0 | 52 / 0 / 0 | 155 / 184 / 255 | 8 / 22 / 21 |
| crossing density | 0.549 / 0.561 / 0.544 | 1.678 / 0.844 / 0.679 | 0.738 / 0.864 / 0.832 | 1.551 / 1.593 / 1.517 |
| mean speed, all active | 0.932 / 0.903 / 0.937 | 0.608 / 0.811 / 0.868 | 0.180 / 0.152 / 0.152 | 0.464 / 0.469 / 0.459 |
| NN median | 1.132 / 1.129 / 1.140 | 0.773 / 0.902 / 0.901 | 1.037 / 1.037 / 1.034 | 0.818 / 0.816 / 0.825 |
| share NN < 0.5 m | 0.013 / 0.011 / 0.012 | 0.030 / 0.008 / 0.006 | 0.000 / 0.000 / 0.000 | 0.012 / 0.008 / 0.005 |

A radius of 0.528 m makes NN spacing match the Viswalk median (1.03–1.04 m), but the crowd jams: 103–117 peds arrive against 340–368,
speed 0.15 m/s, and 155–255 stuck. The zero-direction variant does not rescue it. So the 0.528 hypothesis is rejected under the
current dynamics. This does not prove 0.264 is the host value; the true value is host-supplied and remains open.

## 3. Body contact and isotropic defaults (the task's §3 checks)

### Body contact is off at the library defaults, and the Viswalk inputs leave it off

- `Parameters::Parameters` (`0x18001be50.c:24-25`) sets `P+0x08 = 0` (cap) and `P+0x10 = 10` (stiffness). The body-contact
  force (`0x18002c8e0.c:114-126`) is `min(P+0x08, overlap · P+0x10)` only when `P+0x08 > 1e-11`. So the cap is zero and the term is
  inactive.
- The Viswalk `.inpx` `<walkingBehavior>` carries `aSocIso, aSocMean, bSocIso, bSocMean, lambda, noise, reactToN, sidePref, tau, vd`
  only (`template.inpx`), with no body-contact attribute. So Viswalk does not set `P+0x08` either.
- Only the constructor writes `P+0x08` in the functions I read. The parameter-struct builder (`0x1800181a0` family) is not in the
  corpus, so this is "no writer found", not a proof.

Conclusion: the port's body-contact default is correct (cap 0). It is not the interpenetration cause. The cap is not changed.

### Isotropic term slots

- `Parameters` ctor defaults (`0x18001be50.c:35-36`): `P+0xa0 = 3.0` (ASocIso), `P+0xa8 = 0.2` (BSocIso). The inpx gives
  `aSocIso = 2.72`, `bSocIso = 0.2`. The magnitudes and the range match the slots: `+0xa8 = 0.2` is the range, `+0xa0` the amplitude.
  No swap or scale error found.
- The other mappings also match the names and defaults: `P+0x20/0x28` (ASocMean/BSocMean; ctor 1.0/0.5, inpx 0.4/2.8), `P+0x58`
  (lambda; ctor 0.55, inpx 0.176), `P+0x68` (tau 0.4), `P+0x70` (VD; ctor 2.0, inpx 3.0), `P+0xb0` (ReactToN 8). Wall stiffness
  `P+0x40 = 100` and cap `P+0x38 = 999` are ctor defaults (not in the inpx).

So the iso inputs are right. The iso term's over-repulsion (density rising when it is on) is explained by the anisotropy weight,
not by its amplitude or range (see §1).

### Interpenetration

The earlier elliptical-only run had 20 % of NN distances below 0.5 m. With the zero-direction variant the share is 1.3–1.5 %, matching
Viswalk. The short-range term does not look missing: with the anisotropy weight corrected, the iso repulsion keeps the spacing. That is the
likely reading, not a proven one. The body-contact check agrees, since cap 0 is the binary's default and no body-contact term is
expected.

## 4. Default decision

The task's gate: a configuration becomes the default only if it meets density (0.51–0.59), FD max ≤ 0.95, stuck 0, and NN median within
about 15 % of 1.13 m on all three seeds.

- The **zero-direction variant** meets density, FD max and stuck on all three seeds, but its NN median is 0.895–0.918 m, 19–21 % below
  1.13 m. It fails the NN criterion. It also fails the "decompile-faithful" bar: the `b = 1` walker assumption is not established.
- The **radius 0.528** variants fail on stuck, speed and arrivals.

**Decision: the default is unchanged** (`mean_force: None`, plain mode). No in-repo constructor changes. `zero_anisotropy_dir` is an
opt-in switch with a pinning test. Per the task, the residual is recorded here rather than shipping a variant that fits the aggregates
while the spacing is off.

## 5. What remains

1. **Confirm the flag state of a Viswalk walker** (D3). Settle `AgentTemplate+0x10` bit 0 for the pedestrian types, or trace `Agent+0x108`
   at runtime. If `b = 1` and no activity is attached, the zero-direction variant is the binary's behaviour, and the NN gap (0.91 vs
   1.13 m) is the next thing to explain.
2. **Recover the host's radius** (D4). The value passed to `CreateAgentByPedestrianTypeNo` is not in the corpus. Viswalk's radius is
   not in the `.inpx`. Until found, 0.264 stays an assumption.
3. **NN median gap** (0.91 vs 1.13 m) with the zero variant. Not explained by body contact (off), iso (inputs match) or radius (0.528
   jams). Candidates: the noise term (D9: `CalculateNervousness`, not ported), the blend and turn limit (D7), the potential update rule
   (`GenericModel::GetOrCreateStaticPotentialField`, a shortcut in the port).
4. **Speed overshoot** on seeds 1 and 42 with the zero variant (0.957, 0.965 vs the 0.90–0.94 band).

## Tests and commits

- `cargo test -p vissim_w74 --lib`: 261 passed (260 before, plus `zero_anisotropy_dir_gives_half_plus_lambda_weight`).
- Driver changes (outside the repo): `rust_driver/src/main.rs` takes two optional arguments, `zero_anisotropy_dir` (arg 19) and
  `agent_r` (arg 20).
- Commit: `crates/vissim_w74/src/pedestrian_step.rs` and this doc only. `web/` is not touched.
