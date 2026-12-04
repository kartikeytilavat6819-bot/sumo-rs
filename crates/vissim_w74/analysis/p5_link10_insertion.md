# P5: link 10 (and 8/9) entry shortfall

Date: 2026-12-03. Scratch: `%TEMP%\opencode\p5_link10\` (`measure.py`), SUMO snapshot `%TEMP%\opencode\sumo_snapshot.exe`.
Windows: VISSIM counts use entries in 30.1–330 s (3 seeds). SUMO counts `flow_<link>` departures in 30.1–330 s (10 seeds, `-b 0 -e 330 --step-length 0.1`).

## Answer

1. **The builder truncated every input flow at 60 s.** `tools/vissim/build_scenario.py:438` wrote `end="60"`, so the committed
   `Project1.rou.xml` only generated vehicles in 0–60 s. Link 10 gave **2.5 entries** in the 30.1–330 s window, not ~28.
   This is fixed (`end="330"`).
2. **The 27.8 figure in `demand_poisson_mix.md` was not produced by the truncated builder.** The check harness rewrote
   `end="60"` to `end="330"` before running SUMO. So 27.8 is the 330 s protocol, and the harness hid the bug.
3. **The "30.8" comparator was the wrong window.** 336 veh/h × 330 s = 30.8, but the count window is 30.1–330 s (300 s).
   The in-window nominal is 336 × 300 / 3600 = **28.0**. SUMO delivers 28.7 (10 seeds), which matches.
4. **Insertion blocking is not the cause.** Departure delay on link 10 is 0.20 s mean, 0.6 s p90, 4.1 s max. Only 1 % of
   link-10 vehicles wait more than 2 s. No Rust change was made. `get_secure_gap` is not implicated.
5. **Residual, not explained by SUMO:** VISSIM's link 10 carries 36.3 entries per window (38, 38, 33), about 8 above its
   own 28.0 input. The other three input links are within Poisson noise of nominal. Under Poisson(28) the 3-seed mean
   of 36.3 has p ≈ 0.01. The .inpx has one input for link 10 (`volume="336"`, `STOCHASTIC`) and no second source. The cause
   is on the VISSIM side and is not traced further.

## Per-link table (entries, 30.1–330 s)

Nominal: `vol × 300/3600` in window (`vol × 330/3600` for the full run, for reference). VISSIM: mean of seeds 1–3. SUMO: mean ± sd of seeds 1–10.

| link | input veh/h | nominal in window | VISSIM (3 seeds) | SUMO before (builder as committed, end=60) | SUMO after (end=330) |
|---|---:|---:|---:|---:|---:|
| 5  | 426 | 35.5 (330 s: 39.0) | 32.3 (29, 28, 40) | 3.0 ± 1.8 | 38.2 ± 4.9 |
| 10 | 336 | 28.0 (330 s: 30.8) | 36.3 (38, 38, 33) | 2.5 ± 1.7 | 28.7 ± 5.1 |
| 13 | 351 | 29.2 (330 s: 32.2) | 28.3 (28, 31, 26) | 3.2 ± 1.8 | 29.4 ± 5.3 |
| 23 | 384 | 32.0 (330 s: 35.2) | 32.3 (35, 35, 27) | 3.2 ± 1.7 | 31.4 ± 8.0 |

Before (end=60) SUMO counts fall in 30–60 s only, so the expected value is about 336 × 30/3600 ≈ 2.8 for link 10.
Seed 1 departures per 60 s bin, before: `{0: 21}`. After: `{0: 21, 60: 28, 120: 22, 180: 22, 240: 22, 300: 14}`.
The "after" SUMO column equals the earlier harness run with the in-harness patch, so the patch was an accurate stand-in.

## departDelay of flow_<link> vehicles (after fix, 10 seeds pooled, seconds)

| link | n | mean | p50 | p90 | p99 | max | > 0.5 s | > 2 s |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 5  | 382 | 0.26 | 0.06 | 0.94 | 3.10 | 8.50 | 13.1 % | 2.1 % |
| 10 | 287 | 0.20 | 0.07 | 0.60 | 2.52 | 4.14 | 10.1 % | 1.0 % |
| 13 | 294 | 0.19 | 0.06 | 0.50 | 2.50 | 2.95 | 9.9 % | 1.4 % |
| 23 | 314 | 0.41 | 0.06 | 1.17 | 5.80 | 9.59 | 16.6 % | 4.8 % |

The median is 0.06 s, so the delay is the expected small hold from `departSpeed="desired"` (`build_scenario.py:434-435`).
The tail on links 5 and 23 is larger (up to about 9 s). That is a real queue at the entry but it does not reduce counts
on link 10. Link 10 SUMO entries are at nominal.

## Root cause with evidence

- `tools/vissim/build_scenario.py:438`: `begin="0" end="60"` on every `<flow>`. Introduced in commit `b5a5aee01`,
  and never changed in the builder. The run window is 330 s, and the cal-6 protocol and several harnesses patch it to 330
  (`tools/vissim/cal6_attribution.py:62`, `fidelity_scoreboard.py:152`, `link17_speed_diag.py:64`, `link_throughput_diff.py:153`, and others).
  The builder itself was never corrected, so any run that used its output directly got 60-s demand.
- `tools/vissim/entry_count_check.py:79-80` and `w74_param_sweep_truescale.py:94` relied on that patch: the first
  asserted `end="60"` and rewrote it, the second did the same. Both now assert `end="330"`.
- Input volumes in `D:\PROJECT1VISSIM\Project1.inpx`: links 5/10/13/23 at 426/336/351/384 veh/h, `STOCHASTIC`, one composition
  each. `build_scenario.py` reads these correctly (4 inputs, matching the .inpx).
- Links 8 and 9 are not inputs (`entry_link` 8/9 = 0 in every seed). Their VISSIM traversals (`nosig_seed{1,2,3}_links.csv`:
  36/36, 37/37, 28/29) are close to link 10's entries. SUMO has no flow on them, so their SUMO counts are traversal counts.
  **I did not measure SUMO traversals on links 8/9 in this task.** The 28 % deficit in `headway_comparison.md` §2 was
  measured on the truncated builder and is not re-checked here.

## What changed

- `tools/vissim/build_scenario.py:438`: `end="60"` → `end="330"` (with a one-line comment).
- `tools/vissim/entry_count_check.py`: `SUMO` reads `SUMO_BIN` (so the snapshot can be used); the in-harness patch is replaced by an assert that the builder emits `end="330"`.
- `tools/vissim/w74_param_sweep_truescale.py:94-95`: the assert and replace are changed to match the builder.
- No Rust change. `get_secure_gap` and `mscf_model_wiedemann.rs` were not touched.

## Residual gap

- **VISSIM link 10 at 36.3 vs 28.0 nominal** (unexplained; see Answer 5). SUMO matches its input.
- **Buses:** `pt_lines(…, 60)` at `build_scenario.py:442` still uses 60 as the bus cut-off. The .inpx bus departures are at
  0, 480, 960 … s, so only the dep-0 bus per line is in range and the output is unchanged (2 PT vehicles). It is the same
  class of bug and would drop buses with a 60–330 s departure if the bus schedule changed. The bus-boarding shortcut
  comment (`:80`, "add it for longer runs") is also still open.
- **Shared scenario output:** `%TEMP%\opencode\project1_sumo\Project1.rou.xml` still contains `end="60"` (4 flows).
  It has not been regenerated because `sweep_engine.py`, `dense_validation.py`, and `node1_collision_check.py` read it.
  Re-run `build_scenario.py` to refresh it.
- Measurement is 3 VISSIM seeds and 10 SUMO seeds. The counts are noisy (VISSIM sd 2.9–6.7).
