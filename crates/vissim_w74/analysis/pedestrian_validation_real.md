# Pedestrian model vs real PTV Viswalk 2025 (cross-corridor, 3 seeds)

Date: 2026-12-02. This replaces "no Viswalk export exists" (STATUS.md §4). Every Viswalk number below comes
from PTV Vissim 2025 (SP 11, revision 299188), simulating pedestrians over COM on this machine. Every Rust
number comes from `vissim_w74::pedestrian_scenario::run_scenario`, the crate code unmodified, replaying the
same pedestrians. No synthetic data is used anywhere.

## 1. Is Viswalk usable here? Yes

- On disk: `C:\Program Files\PTV Vision\PTV Vissim 2025\Exe\PedestrianModel.dll` (sha256 `b9d1b623…`),
  `defaults_viswalk.inpx`, and `Diagnostics_Viswalk.xml`. `C:\Users\Public\Documents\PTV Vision\PTV Vissim 2025\
  Examples Training\Pedestrians\` contains about 150 Viswalk example networks.
- The license file (`%APPDATA%\PTV Vision\PTV Vissim 2025\licenses.data`) is encrypted, so the license was
  checked by running it:
  - The PTV example `Counterflow Corridor.inpx` loads through `Vissim.Vissim.25`.
  - `Net.Areas` / `PedestrianInputs` / `WalkingBehaviors` have 3 / 2 / 5 items.
  - `RunSingleStep` produces up to 64 pedestrians at once, and `Net.Pedestrians.GetMultipleAttributes` returns
    their positions.
  - The cross scenario below ran 450 pedestrians per run with no license error.
- About `D:\ptv-re\decomp\PedestrianModel2027`: the decompile target has sha256 `3d90d121…`, which differs from
  the installed 2025 DLL. It is **not** the binary this install runs. Its string literals hold only model and
  STL messages ("No walkable waiting positions inside goal available.", …) and no license, CodeMeter or Viswalk
  strings, so it implies nothing about licensing. Licensing sits in the Vissim exe and CodeMeter. The decompile
  says nothing about whether the runtime is available, and the COM run settles that question.
- Pedestrian attributes over COM: `Speed` and `DesSpeed` are in km/h (displacement/dt ÷ `Speed` = 0.2778 =
  1/3.6). `CoordCentX`/`CoordCentY` are in m. `Width`, `Length` and `Height` exist (one sample: 0.528 / 0.338 /
  1.861 m). `Radius` does not exist.

## 2. Scenario (identical geometry and population on both sides)

The geometry is a cross. The 60 m × 3 m E-W corridor (|y| ≤ 1.5) carries two-way flow (E-bound and W-bound).
At x = 0 it is crossed by a 60 m × 3 m S-N corridor (|x| ≤ 1.5) carrying one-way N-bound flow.

- **Demand.** Three inputs, each 1800 ped/h (`EXACT`), composition 1: Man with IMO-M 30-50, 3.49–5.83 km/h, and
  Woman with IMO-F 30-50, 2.56–4.28 km/h.
- **Origins and destinations.** Each input spawns in a 5 m end zone, and a static route leads to the opposite
  end zone. Viswalk removes a pedestrian on entry to that zone, at ±25.0 m (checked: the last coordinates of the
  completed pedestrians are 24.85–25.0).
- **Run settings.** 300 s, SimRes 10 (dt 0.1 s), seeds 42, 1 and 2, positions exported every step. Each run has
  450 pedestrians (seed 42: 243 Man, 207 Woman). Mean desired speed v0 is 1.13, 1.12 and 1.10 m/s.
- **Viswalk walking behaviour 1, read back over COM.** Tau 0.4, ASocIso 2.72, BSocIso 0.2, Lambda 0.176,
  ASocMean 0.4, BSocMean 2.8, ReactToN 8, Noise 1.2, VD 3.0.
- **Rust side, same population.** Each Viswalk pedestrian is replayed as a `Spawn`:
  - First-seen time minus dt, so its first frame lands at the same time as Viswalk's.
  - First-seen position, and `desired_speed = DesSpeed/3.6`.
  - Initial velocity 0. Viswalk's first `Speed` is 0 too.
  - Goal: a far point along its own corridor, (±1000, 0) or (0, 1000).
- **Rust walls.** The 8 wall segments of the cross outline. The ends are open.
- **Rust parameters (main run).** `ap = as_ = 2.72`, `bp = bs = 0.2`, `lambda = 0.176`, `tau = 0.4`,
  `radius = 0.25` (≈ half the Viswalk width), `cutoff_distance = 3.0`, `max_speed_factor = 1.3`,
  `goal_radius = 0.1`. The grid is 120 × 120 cells of 1 m.
- **Rust arrival.** An agent arrives when it first crosses the same ±25 m line (`run_scenario` never removes
  agents). Agents past that line are dropped from all metrics.
- **Not mapped (the Rust step has no equivalent):** ASocMean/BSocMean (the long-range force), Noise, VD,
  ReactToN, and Viswalk's dynamic-potential routing.

Measurement boxes:
- "EW arm": 5 ≤ |x| ≤ 20, 90 m².
- "SN arm": 5 ≤ |y| ≤ 20, 90 m².
- "crossing": |x|, |y| ≤ 1.5, 9 m².

All metrics are taken after a 30 s warm-up.

Metric definitions:
- **FD points.** 13 boxes of 15 m² (9 m² at the centre) × 27 windows of 10 s. Each point is a time-mean
  density, with the mean speed of the pedestrians inside, normalised by the run's mean v0.
- **Nearest neighbour (NN).** Centre-to-centre distance to the nearest neighbour, sampled every 1 s.
- **Opposing pass distance.** For each pair from different streams that ever came within 2 m: their minimum
  centre distance (0.1 s resolution).

## 3. Results

| metric | VW s42 | Rust s42 | VW s1 | Rust s1 | VW s2 | Rust s2 |
|---|---|---|---|---|---|---|
| arrived (of 450) | 357 | 321 | 368 | 328 | 347 | 314 |
| mean speed, all active [m/s] | 0.937 | 0.765 | 0.932 | 0.728 | 0.903 | 0.756 |
| mean peds in network | 82.3 | 98.3 | 84.6 | 105.5 | 84.1 | 98.6 |
| density EW arm [ped/m²] | 0.345 | 0.359 | 0.355 | 0.356 | 0.358 | 0.356 |
| speed EW arm [m/s] | 0.956 | 0.880 | 0.948 | 0.888 | 0.907 | 0.870 |
| density SN arm [ped/m²] | 0.168 | 0.182 | 0.172 | 0.227 | 0.165 | 0.177 |
| speed SN arm [m/s] | 0.954 | 0.847 | 0.954 | 0.713 | 0.953 | 0.868 |
| density crossing [ped/m²] | 0.544 | 0.671 | 0.549 | 0.784 | 0.561 | 0.804 |
| speed crossing [m/s] | 0.897 | 0.765 | 0.900 | 0.689 | 0.872 | 0.661 |
| travel time E mean [s] (n) | 58.4 (114) | 62.1 (100) | 56.7 (122) | 61.9 (104) | 56.7 (113) | 63.1 (100) |
| travel time W mean [s] (n) | 55.2 (123) | 58.4 (108) | 57.0 (124) | 61.8 (110) | 61.6 (117) | 67.3 (104) |
| travel time N mean [s] (n) | 55.8 (120) | 51.4 (113) | 55.7 (122) | 51.5 (114) | 55.3 (117) | 51.2 (110) |
| stuck at end (< 1 m moved in last 30 s) | 0 | 31 | 0 | 37 | 0 | 28 |
| FD v/v0, ρ 0–0.2 | 0.883 | 0.920 | 0.931 | 0.957 | 0.914 | 0.967 |
| FD v/v0, ρ 0.2–0.4 | 0.839 | 0.800 | 0.839 | 0.833 | 0.839 | 0.838 |
| FD v/v0, ρ 0.4–0.6 | 0.831 | 0.688 | 0.833 | 0.714 | 0.794 | 0.693 |
| FD v/v0, ρ 0.6–0.8 (n VW/Rust ≈ 10/20) | 0.789 | 0.654 | 0.775 | 0.525 | 0.777 | 0.587 |
| FD max ρ (10 s box mean) | 0.884 | 1.410 | 0.886 | 1.418 | 0.929 | 1.737 |
| FD max specific flow ρ·v [ped/m/s] | 0.682 | 0.810 | 0.667 | 0.742 | 0.707 | 0.787 |
| NN distance p1 / p5 / median [m] | 0.49/0.64/1.14 | 0.41/0.51/0.85 | 0.48/0.63/1.13 | 0.42/0.51/0.84 | 0.49/0.63/1.13 | 0.42/0.50/0.83 |
| share of NN < 0.5 m | 0.012 | 0.043 | 0.013 | 0.044 | 0.011 | 0.048 |
| opposing pass distance p5 / median [m] | 0.55/1.41 | 0.42/1.04 | 0.55/1.40 | 0.43/1.09 | 0.54/1.38 | 0.43/1.06 |

Paired travel time (the same pedestrian completed in both runs), Rust − Viswalk:

| seed | n | mean | median | mean abs |
|---|---|---|---|---|
| 42 | 318 | +0.9 s | +1.2 s | 5.6 s |
| 1 | 327 | +2.1 s | +1.9 s | 5.7 s |
| 2 | 312 | +2.7 s | +2.1 s | 6.5 s |

For scale, Viswalk itself varies between seeds by 0.903–0.937 m/s in mean speed and 347–368 in arrivals.

Sensitivity (seed 42 population, Rust only):

| variant | arrived | stuck | crossing ρ / v | NN p5 | share NN < 0.5 m | opposing pass p5 |
|---|---|---|---|---|---|---|
| main (r 0.25, Viswalk A/B/λ/τ) | 321 | 31 | 0.671 / 0.765 | 0.512 | 0.043 | 0.424 |
| radius 0.20 | 351 | 8 | 0.580 / 0.875 | 0.457 | 0.076 | 0.327 |
| crate "STRONG" set (ap 10, bp 0.3, λ 0.5, τ 0.5, r 0.2) | 65 | 66 | 1.331 / 0.200 | 0.686 | 0.000 | 0.704 |

## 4. What this shows

**Close in some places:**
- Arm densities match: EW 0.356 vs 0.353 (mean of the three seeds).
- The free-flow speed ratio at ρ < 0.2 is within 0.03–0.05.
- At ρ 0.2–0.4, v/v0 is within 0.04.
- The median travel times of completed pedestrians differ by only +1–2 s. That sample is biased toward the
  pedestrians that got through.

**Not at parity:**
1. **Throughput.** Rust completes 33–40 fewer pedestrians per run (−9 to −11 %). Mean speed of the active
   pedestrians is 17–22 % lower, and 28–37 agents per run end up pinned against a wall. All the pinned agents
   were pushed through the crossing into the perpendicular arm:
   - seed 42: 11 W-bound and 10 E-bound agents in the SN arm, and 10 N-bound agents in the EW arm;
   - for example, agent 51 (N-bound) entered the EW arm at t = 60.1 s.

   Their single straight-line goal then drives them into a side wall. Viswalk routes with a dynamic potential
   and has 0 stuck pedestrians. This is a structural gap in the scenario driver (no routing, no destination
   areas), not a parameter question. Until goals follow a route or potential, any network with a corner or
   crossing will lose agents.
2. **The crossing is denser and slower in Rust.** Density is 0.67–0.80 vs 0.54–0.56 ped/m². Speed is
   0.66–0.77 vs 0.87–0.90 m/s. Above ρ 0.4, Rust's v/v0 falls 0.1–0.25 below Viswalk's. Viswalk's FD stays flat
   to about 0.78 at ρ 0.6–0.8.
3. **Agents in Rust do not keep the same distance.** Rust agents pass and queue closer:
   - NN p5 is 0.51 vs 0.63 m, and the median is 0.84 vs 1.13 m;
   - the share of NN < 0.5 m is 4× Viswalk's (0.043–0.048 vs 0.011–0.013);
   - opposing pass distance p5 is 0.43 vs 0.55 m, and the median is 1.06 vs 1.40 m.

   Viswalk keeps people further apart at low density. That fits its long-range ASocMean/BSocMean term
   (B = 2.8 m) and VD look-ahead, which the Rust step does not have, but this has not been tested in isolation.
   No radius closes both gaps: r 0.20 improves throughput (351) but packs agents even closer (NN p5 0.46).
   The crate's own "STRONG" set gridlocks this scenario (65 arrivals).

**Literature cross-check (not a Viswalk comparison).** Weidmann (1993, *Transporttechnik der Fussgänger*,
IVT ETH Schriftenreihe 90: v0 1.34 m/s, γ 1.913 m⁻², ρmax 5.4 m⁻²) gives v/v0 = 1.00 / 0.998 / 0.969 / 0.907 at
ρ = 0.1 / 0.3 / 0.5 / 0.7. Both models sit below that curve here: Viswalk at 0.83–0.93 and Rust at 0.53–0.97.
This is expected, because Weidmann fits mostly unidirectional flow and this run has counter-flow plus a
crossing. Only Viswalk is a valid reference for this scenario.

**Verdict:**
- The Rust pedestrian model is **not** at parity with Viswalk on this scenario.
- Arm density and low-density speed agree.
- Throughput, crossing density and speed, the high-density part of the FD, and interpersonal distance all
  differ by more than Viswalk's seed-to-seed spread.
- Nothing here validates the force formulas against the binary. `pedestrian_step.rs` is still textbook Helbing
  (its own `shortcut:`).

## 5. Reproduce

All scripts are outside the repo, in `%TEMP%\opencode\viswalk_val\`:

- `gen_inpx.py`: builds `cross.inpx` from the PTV example `Counterflow Corridor.inpx`.
- `run_cross.py <inpx> <out.csv> <seed>`: COM run, every-step export with columns
  `seed,t,No,CoordCentX,CoordCentY,Speed,DesSpeed,PedType`.
- `make_spawns.py`: Viswalk export to a Rust spawn list.
- `rust_driver/`: a cargo bin with a path dependency on `crates/vissim_w74`, built in its own target dir.
  Call it as `ped_driver spawns.csv frames.csv ap bp as bs lambda tau radius cutoff`.
- `metrics.py`, `summary.py`: all the numbers above.

The data is in the same directory: `vw_seed{42,1,2}.csv`, `rs_vwparams.csv` (s42), `rs_seed{1,2}.csv`,
`rs_r020.csv`, `rs_strong.csv`.

## 6. Independent replication: second session, different scenario (appended)

A second session ran the same task in parallel without seeing §1–5. It used its own scripts and data, and
reached the same answer on availability: **Viswalk works here.**
- `Vissim.LicenseInfo.LicenseIncludesModule` lists no Viswalk module. Its enum has no pedestrian entry.
- Pedestrians are still generated, routed and removed. COM `Pedestrians.AddPedestrianOnAreaAtCoordinate`
  works, with x/y relative to the area centroid and DesiredSpeed in km/h.

Below is what this replication adds, and where it disagrees.

**Scenario.**
- The corridor is 50 m × 4 m with two-way flow (E-bound and W-bound). It is crossed at x = 23.5–26.5 by a
  3 m N-bound arm (y = −10 to 14). Spawn and sink areas sit 2 m beyond each end.
- Population: 650 pedestrians over 300 s. Each corridor direction carries 0.4, then 0.8, then 1.6 ped/s in
  three 100 s stages, and the crossing carries 0.3 ped/s.
- **Identical population on both sides.** The spawn plan is generated once (seeded) and fed to Viswalk via
  `AddPedestrianOnAreaAtCoordinate`: same time, same position, desired speed from the crate's
  `desired_speed_from_draw(N(0,1))`. Then *the Viswalk add log* is replayed into `run_scenario`.
  - Mean v0 is 1.35 m/s with sd 0.49; 232 of the 650 sit at a clamp bound.
  - The add log is byte-identical across seeds 1, 2 and 3, with 0 add failures.
- Viswalk ran with walking behaviour 1 at its defaults (as in §2), pedestrian type 100, SimRes 10, seeds 1–3,
  sampled every 0.5 s.
- Rust ran with two parameter sets:
  - `rs_vwpar`: ap = as = 2.72, bp = bs = 0.2, λ 0.176, τ 0.4, r 0.27. Viswalk's mean body width over COM is
    ≈ 0.54 m.
  - `rs_crate`: the crate's STRONG set (ap 10, bp 0.3, λ 0.5, τ 0.5, r 0.2).
  - Both use dt 0.1, cutoff 3.0 and clamp 1.3.
- **Measurement.** Two boxes, x 5–20 and x 30–45, both at y 0–4, pooled (120 m²).
  - Travel time is interpolated between line crossings: x 0↔50 for E and W, y −10→12 for N. Viswalk deletes N
    pedestrians when their body touches the sink at y = 14, so 14 is never sampled.
  - "Passing pairs" are E/W pairs with |Δx| < 0.5 m. For each pair, the minimum centre distance is taken.

| metric | VW s1 / s2 / s3 | rs_vwpar | rs_crate |
|---|---|---|---|
| speed E / W, stage 1 (ρ ≈ 0.15) [m/s] | 1.12–1.12 / 1.20–1.23 | 1.112 / 1.209 | 1.087 / 1.195 |
| speed E / W, stage 2 (ρ ≈ 0.39) [m/s] | 1.02–1.03 / 0.99–1.00 | 0.984 / 0.924 | 0.788 / 0.838 |
| speed E / W, stage 3 [m/s] | 0.80–0.85 / 0.84–0.87 (ρ 0.89–0.93) | 0.650 / 0.655 (ρ 1.10) | 0.418 / 0.471 (ρ 1.15) |
| completed E / W / N in 300 s | 168–175 / 174–175 / 82–83 | 126 / 148 / 78 | 78 / 74 / 61 |
| median TT E / W / N [s] | 42.4–43.3 / 37.1–38.6 / 18.2–18.9 | 45.7 / 51.2 / 19.5 | 73.1 / 57.3 / 25.4 |
| median TT / free-flow ideal, stage-1 entrants, E / W | 1.08–1.10 / 1.07–1.09 | 1.15 / 1.13 | 1.41 / 1.25 |
| NN distance p1 / p5 / median [m] | 0.33 / 0.42 / 0.72 | 0.36 / 0.43 / 0.64 | 0.57 / 0.62 / 0.78 |
| agent-samples with NN < 0.3 m | 135–143 of ≈ 49.7k | 79 of 56.4k | 0 of 64.3k |
| passing pairs p5 / median / min [m] | 0.43 / 1.00–1.04 / 0.14–0.17 | 0.45 / 0.96 / 0.16 | 0.66 / 1.05 / 0.35 |
| minimum centre distance, any pair, corridor + arm, whole run [m] | 0.137 / 0.135 / 0.166 | 0.162 | 0.349 |

Fundamental-diagram points use 10 s windows over both boxes (ρ in ped/m², v in m/s):

| ρ range | Viswalk s1–s3 | rs_vwpar | rs_crate |
|---|---|---|---|
| ≈ 0.06–0.20 | v 0.96–1.45 | v 1.0–1.39 | v 1.0–1.38 |
| ≈ 0.3–0.5 | v 0.88–1.12 | v 0.86–1.04 | v 0.67–0.85 (ρ 0.39–0.54) |
| ≈ 0.9–1.0 | v 0.75–0.89 | v 0.70–0.72 | v 0.54 |
| max 10 s ρ / max ρ·v | 1.03–1.23 / 0.85–0.89 | 1.32 / 0.78 | 1.42 / 0.55 |

Weidmann (same constants as §4) gives v = 1.30, 1.06 and 0.95 m/s at ρ = 0.5, 1.0 and 1.2. Viswalk at ρ ≈ 1
is ≈ 0.7–0.84 × Weidmann; rs_vwpar is ≈ 0.66 ×. Bidirectional flow plus a crossing is expected to fall below a
unidirectional fit, so this is a literature sanity check, not a reference.

**Agreement with §4:**
- Rust with Viswalk's A/B/λ/τ matches Viswalk at low density, within ≈ 3 % on speed in stage 1.
- It falls 20–25 % slower near 1 ped/m² and completes fewer pedestrians.
- The crate's STRONG set is far off from 0.4 ped/m² upward.
- Not at parity.

**Disagreement with §4, point 3 (distance keeping).** With an identical population (same spawn times,
positions and desired speeds), the close-range spacing of rs_vwpar matches Viswalk:
- NN p5 is 0.43 vs 0.42 m.
- Passing p5 is 0.45 vs 0.43 m, and the minimum is 0.16 vs 0.14–0.17 m.
- rs_vwpar has fewer, not more, sub-0.3 m contacts.

Only the median NN is smaller in Rust (0.64 vs 0.72 m). So "Rust agents pass closer" does not hold in general.
In §3 it may come from the different population (Viswalk's own slower v0 distribution), from r 0.25 vs 0.27,
or from the crossing and routing artefacts §4.1 describes. This has not been isolated.

This scenario has no corner turns, because every goal is straight ahead. It therefore does not exercise the
missing routing that §4.1 found.

**Decompile note.** `PedestrianModel2027` (a different build from the installed DLL, see §1) contains named
`ComputeForcesWithFellow`, `CalculateDrivingForce` and `Layer::GetForce`. The "not decompiled yet" shortcut in
`pedestrian_step.rs` could therefore be upgraded from that decompile. That was not attempted here.

**Existing pedestrian data in Project1: none.**
- The 1084 `D:\PROJECT1VISSIM\Project1.results\*.db` files each hold only a `SIMULATIONRUN` table. None has a
  pedestrian or area table.
- `D:\PROJECT1VISSIM\Results\` is empty.
- `Project1.inpx` has no `<areas>` and no `<pedestrianInputs>`, only the default pedestrian
  types, classes and compositions.

So the scenario above was built from `defaults_viswalk.inpx`.

**Exports (stable id = Viswalk `No`, which is unique within a run).** The files are in
`%TEMP%\opencode\vissim_ped\`:
- `vw_s{1,2,3}_traj.csv`: columns `t,no,x,y,speed_kmh,des_kmh`, sampled every 0.5 s.
- `vw_s{1,2,3}_spawns.csv`: columns `t,no,group,x,y,v0_ms,planned_t`.
- `rs_viswalk.csv` and `rs_crate.csv`: columns `t,no,x,y,speed_ms`, using the same `no`.
- `table.md`.

**Reproduce.** Everything is in `%TEMP%\opencode\w74ped\`:
- `spawns.py`: the plan.
- `vw_net.py` and `run_viswalk.py <seed> <out>`: Viswalk COM.
- `rustdrv/`: the driver. It is a path dependency on `crates/vissim_w74`, built in its own target dir. Call it
  as `w74ped_drv <spawns.csv> <out.csv> crate|viswalk`.
- `analyse.py`: the analysis.
- Data: `vw_s{1,2,3}_{traj,spawns}.csv`, `rs_crate.csv`, `rs_viswalk.csv`, and the full table with all FD
  windows in `table.md`.
