# Adversarial audit of "the Rust VAP runtime matches VISSIM"

Date: 2026-12-02. Claim under test: `vap_vs_rbc_verdict.md` ("VAP matches", "every event within 0.2 s").
**Verdict: partially verified. The report overstates it.** The controller logic (phase order, calls,
gap-out and max-out decisions) reproduces VISSIM on every busy run, including a held-out seed. The timing does
not match exactly: Rust never makes VISSIM's occasional extra 0.1 s. With busy detectors the replayed input
hides this. With idle detectors the error builds up.

## 1. Method (rebuilt from scratch)

- Own driver `%TEMP%\opencode\vap_audit\audit.py`. It does not use `drive.py`, `det2vap.py` or the `s*_vapdet_*.csv` files.
  - SG timings and the 8 detector ports are read directly from `D:\PROJECT1VISSIM\Project1.inpx` (SC 1).
  - It uses `Proj1.VAP` and `8_phases_2_puafile (1).pua` unchanged.
  - Detector input for each tick comes straight from the raw COM log `sigon_seed{s}_det.csv`:
    `occupancy=Occup`, `headway=GapTm`, `front_ends=Impulse`, `rear_ends=0`.
  - `Proj1.VAP` reads only `Occupancy()` and `Headway10()`, so `rear_ends` is irrelevant.
- `vissim-engine.exe vap` (`sumo-rs-target\debug`):
  - The binary was built at 10:38:30. That is after the last write to `vap_runtime.rs` (10:38:13).
  - `crates/vissim_w74/src` has no diff against HEAD (the last src commit is `2dbd1f60e`).
  - I did not rebuild it. These numbers are therefore for the current code, not for the 10:32 binary the report used.
- Engine step n (t = n/10) gets the detector rows at t = n/10 and is compared with VISSIM's state at the end of tick n.
  Comparison covers 3300 ticks per run, all 8 SGs.
- New VISSIM 2025 runs, made with the unchanged `det_sg_probe.py` on a scratch copy of the network.
  The copy is byte-identical to `D:\PROJECT1VISSIM` apart from `debug="false"`.
  - **Seed 4**: held out, never used for tuning.
  - **Idle**: seed 1 with every vehicle input set to 0 and the PT departures removed. No detector is occupied in any tick.

## 2. Match rate (measured here)

| run | ticks, all 8 SGs equal | seconds, all 8 equal | events paired / order identical | offsets, Rust − VISSIM (ticks) | first divergence |
|---|---|---|---|---|---|
| seed 1 | **99.55 %** | 100 % | 100/100, yes | 0: 74, −1: 26 | t=34.1 s, SG3/7 GREEN 1 tick early |
| seed 2 | **99.36 %** | 100 % | 98/98, yes | 0: 60, −1: 36, −2: 2 | t=36.3 s, SG3/7 GREEN early |
| seed 3 | **99.18 %** | 100 % | 102/102, yes | 0: 62, −1: 32, −2: 8 | t=34.1 s, SG3/7 GREEN early |
| seed 4 (held out) | **99.18 %** | 98.8 % | 98/98, yes | 0: 56, −1: 34, −2: 8 | t=128.9 s, SG1/5 GREEN early |
| idle (no vehicles) | **97.82 %** | 100 % | 74/74, yes | −2: 46, 0: 18, −3: 6, −1: 2, −4: 2 | t=58.1 s, SG2/6 GREEN early |

Rust is never late. On seeds 1–4 the worst case is −0.2 s and the longest single-SG mismatch is 2 ticks.
Over all four seeds, 99.3 % of ticks match.

## 3. Failure surface

- **Tuned vs held-out seeds.** Commit `2dbd1f60e` tuned the display timers on seeds 1–3. Seed 4 scores the
  same (99.18 %), so there is no seed overfitting.
- **Busy vs idle.**
  - In the signals-on runs the only idle ticks (125–199 of them) are at the start, before the first arrival.
    There, all of them match.
  - The zero-demand run is the real idle test:
    - The first error is at 58.1 s. VISSIM greens SG2/6 0.1 s after the 5 s intergreen ends; Rust greens exactly at the end.
    - Rust's 58.0 s idle cycle never gets VISSIM's occasional extra tick (VISSIM cycle lengths 58.0/58.1/58.2 s).
    - The offset grows: −1, then −2 from 66 s, −3 at 290 s, −4 at 307.5 s. It does not re-lock.
    - The report's bound ("every event within 0.2 s") is false here, and the drift will keep growing on longer idle periods.
- **What happens at the first divergence (seed 1, tick 341).**
  - SG4/8 end green (AMBER) at 29.1 s, and the PUA intergreen K4→K3 is 5 s. Rust greens SG3/7 at 34.1 s, VISSIM at 34.2 s.
  - Across seeds 1–3, Rust greens exactly at intergreen expiry in 66/66 cases. VISSIM does so in 44 and is 1 tick later in 22
    (SG1/5 and SG3/7; on seed 4 also SG2/6).
  - The −1 then carries through AMBER and RED until a detector-driven gap-out re-locks it.
  - This is a systematic, unmodelled VISSIM +0.1 s. It is not the "sub-tick jitter from `det2vap.py` rear_ends" that the
    report guesses: the VAP never reads rear ends, and the effect also appears with no vehicles at all.
- **Input alignment.** Shift 0 is best on every seed. Shifting the detector input by +1 tick gives 99.0–99.2 %,
  and by −1 tick 92.6–98.2 %.

## 4. Circularity / independence

- The expected states and the detector inputs come from the **same closed-loop VISSIM run**.
- This is a legitimate conformance test of a deterministic controller function, inputs → displays. Rust is not compared
  with itself, and the test is discriminative:
  - feeding another seed's detector log gives 20–45 %;
  - an all-empty input gives 7–30 %;
  - blanking port 21 or 61 alone gives 4–16 %.
- It still hides errors in two ways:
  1. **Re-anchoring.** Gap-outs fire when VISSIM's own `GapTm` crosses 3.0 s, at the same absolute tick for both engines.
     So every gap-out resets Rust's timing error. Errors in max-out, min-green and intergreen timers cannot build up in
     busy replays. The idle run shows what happens without this reset.
  2. **Per-second sampling.** It reports 100 % where per-tick is 97.8–99.5 %, because the misses are 1–2 ticks wide.
- It is also open loop: vehicles never react to Rust's displays.
- **Independent for the logic, not independent for the exact timing.** Seed 4 is the only run that played no part in
  tuning. Its result supports the logic claim.

## 5. Verdict

**Partially verified.**
- "VAP reproduces VISSIM's control decisions": verified on 4 busy seeds, one held out (every event paired, same order, 99.2–99.6 % of ticks).
- "Matches VISSIM / within 0.2 s": overstated.
  - Rust misses a systematic +0.1 s that VISSIM sometimes adds after the intergreen and in cycle timing.
  - Under idle detectors the offset grows without bound (−0.4 s by 307 s).
  - The busy-run bound holds only because the replayed detectors re-anchor the timing.

Reproduce: `python -I audit.py <ref_dir> <out_dir> <seeds…>` in `%TEMP%\opencode\vap_audit`. New VISSIM logs:
`sigon_seed4_*.csv` and `sigon_seed9_*.csv` (idle, `net0\` = zero-demand copy). Per-tick dumps: `out\s{n}_ticks.csv`.
