# P5 + P6: Project1 demand as Poisson arrivals with a VISSIM vehicle mix

Date: 2026-12-03. Scope: `tools/vissim/build_scenario.py` (demand generation only). No Rust edited, no build, no commit.
Scratch scripts and raw output: `%TEMP%\opencode\p5p6\` (`gen_new.py`, `run_p5p6.py`, `run_log.txt`, `results.json`, `runs/`, `traj/`).

## What the builder already did, and what changed

Inspecting the committed builder before editing showed that most of P5 and P6 is already in `build_scenario.py`:

- **Arrivals (P5):** each input is emitted as `<flow period="exp(1/mean headway)">`, so inter-departure times are exponential, which is a Poisson process. The rates are unchanged (351/336/384/426 veh/h).
- **Mix (P6):** `vehicle_types()` builds one `vTypeDistribution` per VISSIM vehicle composition, with the composition's `relFlow` weights. Project1's composition 1 is 0.93 / 0.05 / 0.02 for types 100 / 190 / 200. The 2 PT buses (type 300) stay as separate `vehicle` elements with their stops.

The only edit is `vClass`: the new vTypes carry `vClass` = passenger (100), delivery (190), truck (200). `VCLASS` is a three-entry dict next to `W74_PARAMS`.

**Two corrections to the brief:**

1. **The 84 / 6 / 5 / 4 % split is not the input mix.** It is the time-weighted share of trajectory samples in the VISSIM CSV (seed 1: 83.9 / 6.4 / 5.3 / 4.5). It counts how long each type stays in the network. The vehicle-count share is 88.7 / 6.3 / 3.5 / 1.4 (seed 1), and the input composition says 93 / 5 / 2 (type 300 is not a stochastic input). Hard-coding 84 / 6 / 5 / 4 would inject about 4 % extra random buses, which VISSIM does not have. The builder keeps the `.inpx` composition.
2. **`departType="probability"` is accepted but not honoured.** The new binary returns rc 0, and no crate reads `departType`, so the attribute is most likely ignored and the flow would run at a fixed period. `period="exp(...)"` already gives exponential headways, so the trips-schedule fallback was not needed.

## Measurement protocol

- Net: the frozen cal4 net `cal4\frozen\corr.net.xml`, which has no split connectors. The new demand was generated against that net (`gen_new.py`), so the only changes are arrivals, mix and vType parameters.
- Old demand: `cal4\frozen\corr.rou.xml` (`vehsPerHour`, one `vissimCar`, `departSpeed="max"`).
- New demand: the builder's output (exp periods, 3 vTypes with mix, `departSpeed="desired"`, length/accel/speedFactor from VISSIM). It is therefore larger than P5 + P6 alone. The vType parameters were already in the committed builder.
- Window and metrics follow cal4 (`cal4.py` `profile` / `pair` / `vissim`): `-b 0 -e 330 --step-length 0.1`, speed MAE over 30.1–330 s against VISSIM seeds 1–3. Headways come from tripinfo departures, following `entry_headway_sd.md`.
- SUMO seeds 1–5 per config. Old demand on the new binary (`olddem/newbin`) is the brief's "before" for MAE. The cal4 "before" value (6.89) is a 10-seed number.

## Results

### (a) Entry headway sd (brief's definition: gaps pooled over all entry links, within-seed)

| | mean [s] | sd [s] |
|---|---:|---:|
| VISSIM, seeds 1–3 | 9.07 | **8.46** (brief: 8.32) |
| SUMO old demand, 5 seeds | 9.62 | **0.88** (reproduces the brief) |
| SUMO new demand, 5 seeds | 9.66 | **9.71** (old bin) / **9.72** (new bin) |

Per entry link (sd of the link's own gaps):

| link | VISSIM | old demand | new demand (new bin) |
|---|---:|---:|---:|
| 5 | 9.06 | 0.05 | 8.10 |
| 10 | 7.78 | 0.04 | 11.58 |
| 13 | 8.97 | 0.05 | 9.76 |
| 23 | 8.05 | 0.04 | 9.04 |

The pooled sd overshoots (9.7 vs 8.5) because SUMO's per-link rates are spread more widely than VISSIM's realised rates. Link 10 gets 27.8 entries per seed against VISSIM's 38. Within a link the new demand matches VISSIM closely. The brief's target of about 8.3 is met per link and overshot pooled.

### (b) Entry counts (per 330 s run; SUMO = mean of 5 seeds, VISSIM = mean of seeds 1–3)

| link | nominal veh/h → per 330 s | old demand | new demand | VISSIM |
|---|---|---:|---:|---:|
| 5 | 426 → 39.0 | 37.0 | 36.8 | 35.3 (seed 1: 32) |
| 10 | 336 → 30.8 | 29.2 | 27.8 | 38.0 (seed 1: 39) |
| 13 | 351 → 32.2 | 30.0 | 30.0 | 31.7 |
| 23 | 384 → 35.2 | 32.8 | 29.4 | 34.7 |

The brief's "before: link 5 = 33 vs ~39 in VISSIM seed 1" does not reproduce. Old demand gives 37 on every seed (vehsPerHour is deterministic). VISSIM seed 1 has 32 non-bus entries on link 5; the ~39 is its link 10 count.

### (c) Link speed MAE (mph; 5 seeds × 3 VISSIM seeds)

| demand | binary | MAE | collisions (5 seeds) | emergency-brake warnings |
|---|---|---:|---:|---:|
| old | old (cal4) | 6.73 | 27 | 72 |
| old | new | 6.59 | 28 | 65 |
| new | old | 5.76 | 39 | 77 |
| **new** | **new** | **5.40** | 36 | 76 |
| new, no vClass (diagnostic) | new | 5.22 | 32 | 77 |

Demand accounts for about −1.0 mph of the total −1.2 (old/new: 6.59 → 5.40). The binary accounts for about −0.36 with new demand and −0.14 with old. Removing vClass would help by 0.18 mph and about 4 collisions over 5 seeds. That is within seed noise, so I kept vClass as the brief asked.

Collisions and emergency braking are present in the baseline too. The cal4 secure runs give 1–10 collisions per 330 s run (mean 5.4), which matches the old-demand rate here (27/5).

### (d) Matching cap (brief's question: is the 63.5 % cap lifted?)

Per-vehicle matching by entry time (same entry link, ±5 s, greedy one-to-one, `traj_cmp/compare.py` copy, seeds 1–3, new binary):

| demand | matched / VISSIM | matched / SUMO |
|---|---:|---:|
| old (regular arrivals) | **63.5 %** (77/73/74; reproduces the 63.5 % in `trajectory_comparison.md`) | 65.5 % |
| new (Poisson arrivals) | **51.3 %** (54/65/62) | 52.3 % |
| chance level: independent Poisson streams, same counts (Monte Carlo, 600 draws) | **51.6 %** (sd 3.8) | |

**The cap is not lifted. Matching fell to chance.** The 63.5 % came from regular spacing. A regular stream always has a SUMO entry within ±5 s of each VISSIM entry, so it scores above chance without any real agreement. Two independent Poisson streams cannot match better than about 52 % under this metric, whatever the car-following model does. The metric cannot be used to test arrival timing, so the 63.5 % should not be read as a model limit. A fair test needs a distributional metric (headway distribution, counts per window), or a shared arrival sequence, which the two simulators do not have.

## What P5 and P6 moved

- **P5 (arrivals):** pooled sd 0.88 → 9.71 s (VISSIM 8.46). Per-link sd about 0.05 → 8.1 on link 5. Speed MAE fell about 1.0 mph of the total 1.2. The arrival change is the main gain.
- **P6 (mix):** the 93 / 5 / 2 input mix with `vClass` was already in the committed builder. Adding `vClass` cost 0.18 mph (within noise). It did not reduce collisions.

## Not done

- No Rust change, no `cargo build`, no commit. The scoreboard row was not re-run.
- `departType` was checked only by "accepted, no reader in crates". The Rust flow parser was not traced.
- Fullmodel (`vissimW74FullModel`) was not run for the new demand.
- VISSIM headways use only vehicles visible from t = 30.1 s, as in `entry_headway_sd.md`. SUMO counts all departures in 0–330 s. Early entries that left before 30.1 s are missing from the VISSIM side.
- Per-link entry counts differ from nominal (link 10: 27.8 vs 30.8). Resolved in `p5_link10_insertion.md`: the builder wrote `end="60"` (fixed to 330), the 30.8 comparator used a 330 s window while counts use 30.1–330 s (in-window nominal 28.0, SUMO 28.7), and insertion delay is small (link 10 mean 0.20 s). Open: VISSIM's link 10 carries 36.3 vs its 28.0 input; not explained.
