# VAP closed loop: SUMO signals driven by the VAP engine vs VISSIM SG logs

**Verdict: FAIL. Target is >= 90 % of seconds with all 8 SGs equal; closed loop gives 22-48 % (real engine).**
Open loop (`vap_verdict_rerun.md`) is 100 %, so the VAP engine is not the cause. The loop is broken by the detector input.

Setup: `tools/vissim/vap_closed_loop.py` (SUMO loop detectors -> `vissim-engine vap` -> `setRedYellowGreenState("1")`, 0.1 s steps,
3300 ticks, replayed VISSIM departures, `sig_stop.net.xml`). Compared with `sigon_seed{N}_sg.csv`. `--self-test`: ok.

## Results (real `vissim-engine.exe`, debug build)

| seed | all-8-SG equal (per second) | VISSIM SG events with counterpart (same sg+state, within 1 s) | max event offset | first diverging tick (engine answer vs VISSIM) |
|---|---|---|---|---|
| 1 | 41.2 % | 18 / 92 | 76.1 s | 659 (65.9 s): SG2, SG6 SUMO GREEN, VISSIM AMBER |
| 2 | 22.4 % | 6 / 90 | 40.7 s | 313 (31.3 s): SG4, SG8 SUMO GREEN, VISSIM AMBER |
| 3 | 47.9 % | 24 / 94 | 98.9 s | 686 (68.6 s): SG2, SG6 SUMO GREEN, VISSIM AMBER |

(The script's one-tick SUMO state delay does not matter: "SUMO state shifted -1 tick" gives the same percentages.)
Max offset = for each VISSIM event, distance to the nearest SUMO event of the same sg+state, maximum over events; no event was unmatched at any distance.

## Detector impulse at the first diverging tick (ticks, 0.1 s; SUMO `front_ends` vs VISSIM `Impulse` in `sigon_seed{N}_det.csv`)

- seed 1, up to tick 659: port 21 SUMO 224,547,591 vs VISSIM 240,526,556; port 31 193,394,439 vs 204,373,397;
  port 41 190,218,358 vs 200,221,392; port 51 SUMO 613 vs VISSIM 448; port 61 241,535,566,591,613,638 vs 261,525,562,576,605,625; port 81 458 vs 433.
- seed 2, up to tick 313: port 21 120 vs 126; port 31 168 vs 178; port 41 121,218,257,288 vs 140,203,228,279. Other ports silent in both.
- seed 3, up to tick 686: port 21 SUMO 134,514,559,599,637,673 vs VISSIM 142,492,517,536,559,574,600,614,651 (VISSIM has 3 more);
  port 41 225,245,358 vs 227,240,418; port 61 274,502,543,583,622,644 vs 290,492,517,537,558,628; port 81 293,376 vs 292,384.

## Cause

The SUMO detectors do not reproduce VISSIM's detector calls, so the VAP gets different inputs and its phases drift apart (offsets of tens of seconds).
- Count: whole run SUMO 84 / 87 / 84 impulses vs VISSIM 128 / 130 / 126 (about 33 % missing; seed 3 shows several VISSIM calls with no SUMO call).
- Timing: the first impulses of each port come 0.1-2 s from VISSIM's (seed 1 port 21: -1.6 s, port 31: -1.1 s; seed 2 port 41 first call -1.9 s, port 21 -0.6 s, port 31 -1.0 s;
  seed 3 port 61 -1.6 s). Mostly SUMO is early, but port 51 in seed 1 is +16.5 s late. Because the VAP is stateful, one early/late/missing call moves a phase by a whole cycle step.
- Paired in-order offsets (SUMO-VISSIM) range -29 s .. +154 s, mean |d| 33-50 s, but pairing is index-based and breaks after the first missing call, so only the early ticks above are meaningful.
- The first divergence is a green that SUMO's VAP keeps while VISSIM's already shows amber (SG2/6 or SG4/8), i.e. a gap-out VISSIM got and SUMO did not (or got late).

Likely next step (not done): replace the induction-loop approximation of DetectorInput by VISSIM's real detector geometry/position, and check why ~1/3 of calls are lost (vehicle stop/replay speed over the loop, loop length, `Detector.read` front-end window `t - DT`).

## Reproducibility note

Same script with the default in-process Python mirror (`--engine py`, same VAP logic) gave the same level but not identical numbers:
eq 36.4 / 22.4 / 56.1 %, events 18/92, 6/90, 18/94, first diverging tick 341 / 313 / 341. Seed 2 matched the real engine exactly; seeds 1 and 3 differ,
so SUMO-side detector data are not fully deterministic between runs (or the mirror differs from `vap_runtime.rs`); not investigated. Verdict is the same either way.

## Repro

```
export CARGO_TARGET_DIR=/c/Users/karti/sumo-rs-target
cargo build -p vissim_w74 --bin vissim-engine
python tools/vissim/vap_closed_loop.py --self-test
# real engine, ~30 min per seed (stateless CLI replays all steps each tick); seeds run in parallel
python tools/vissim/vap_closed_loop.py --seeds 1 --engine 'C:\Users\karti\sumo-rs-target\debug\vissim-engine.exe'
python tools/vissim/vap_closed_loop.py --seeds 2 --engine 'C:\Users\karti\sumo-rs-target\debug\vissim-engine.exe'
python tools/vissim/vap_closed_loop.py --seeds 3 --engine 'C:\Users\karti\sumo-rs-target\debug\vissim-engine.exe'
# fast mirror: python tools/vissim/vap_closed_loop.py --seeds 1 2 3
```
Inputs: `%TEMP%\opencode\sig_replay` (net, routes, loops), `%TEMP%\opencode\vissim_ref` (`sigon_seed{N}_sg.csv`, `_det.csv`); dumps in `sig_replay\cl_dump_s{N}.json`.
