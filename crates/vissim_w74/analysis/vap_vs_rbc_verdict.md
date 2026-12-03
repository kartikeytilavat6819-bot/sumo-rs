# Rust VAP vs Rust RBC against VISSIM signals-on traces (STATUS.md section 3)

Date: 2026-12-02. **Verdict: the Rust VAP runtime matches VISSIM. The Rust RBC runtime does not.**

## 1. Data

VISSIM 2025 signals-on runs (SC 1 `debug="false"`, see `vissim_reference_runs.md` §3), seeds 1–3, 0–330 s:

- SG state changes: `%TEMP%\opencode\vissim_ref\sigon_seed{1,2,3}_sg.csv` (`t,sc,sg,state`, 0.1 s).
- Detector log from the same run: `%TEMP%\opencode\vissim_ref\sigon_seed{1,2,3}_det.csv`, converted to the
  `--detectors` format by `vissim_ref_scripts\det2vap.py` (shift 0) into `s{1,2,3}_vapdet_sh0.csv`.
  For seed 1, `sigon_seed1_sg2.csv` (from the detector run) is byte-identical to `sigon_seed1_sg.csv`.

## 2. Method

`%TEMP%\opencode\vap_vs_rbc\drive.py` feeds the same 3300 ticks (10 Hz) of recorded VISSIM detector
input to the compiled Rust binary `C:\Users\karti\sumo-rs-target\debug\vissim-engine.exe`. That binary was
built at 10:32, after the last commit to `crates/vissim_w74/src` (07:30):

- `vissim-engine vap`: `Proj1.VAP`, the PUA, and the `.inpx` SG timings and ports from `D:\PROJECT1VISSIM` (read only).
- `vissim-engine rbc`: the phases from `run_signalized.py::project1_rbc_phases`. Actuation follows the
  `SignalEngine::Rbc` rule: `front_ends > 0 || occupancy > 0` on port `10*i+1` calls SG i.

VISSIM events are expanded to a state per tick. Engine step n (t = n/10) is compared with VISSIM tick n.
"Per-second" means sampling at t = 1, 2, …, 330 s. `events.py` pairs the k-th (SG, state) event of each
source. The per-tick dump is in `s{seed}_ticks.csv`.

## 3. Per-second agreement (fraction of 330 samples)

| seed | engine | sg1 | sg2 | sg3 | sg4 | sg5 | sg6 | sg7 | sg8 | all 8 SGs equal |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | VAP | 1.000 | 0.997 | 0.997 | 0.994 | 1.000 | 0.997 | 0.997 | 0.994 | 0.985 |
| 1 | RBC | 0.806 | 0.779 | 0.770 | 0.709 | 0.824 | 0.694 | 0.785 | 0.658 | 0.206 |
| 2 | VAP | 1.000 | 0.997 | 1.000 | 0.997 | 1.000 | 0.997 | 1.000 | 0.997 | 0.991 |
| 2 | RBC | 0.800 | 0.415 | 0.806 | 0.330 | 0.785 | 0.491 | 0.833 | 0.312 | 0.030 |
| 3 | VAP | 1.000 | 0.994 | 0.991 | 0.994 | 1.000 | 0.994 | 0.991 | 0.994 | 0.976 |
| 3 | RBC | 0.818 | 0.709 | 0.773 | 0.739 | 0.852 | 0.742 | 0.785 | 0.673 | 0.236 |

Per-tick mean agreement: VAP 0.999 / 0.998 / 0.998, RBC 0.751 / 0.597 / 0.764.

## 4. Event-level comparison

| seed | VISSIM events | VAP events | VAP offset (engine − VISSIM, ticks) | VAP longest mismatch | RBC events | RBC unmatched | RBC longest mismatch |
|---|---|---|---|---|---|---|---|
| 1 | 92 | 92 | −1: 34, 0: 56, −2: 2 | 0.2 s | 78 | 14 | 32.5 s (sg8) |
| 2 | 90 | 90 | −1: 42, 0: 46, −2: 2 | 0.2 s | 76 | 17 | 69.1 s (sg8) |
| 3 | 94 | 94 | −1: 34, 0: 44, −2: 16 | 0.2 s | 81 | 13 | 52.9 s (sg2) |

**VAP.** Every VISSIM event has a counterpart with the same SG and state, in the same order, and none is
later than VISSIM. The worst case is 0.2 s early. The first divergence is at t = 8.0 s: Rust puts SG2/6 to
AMBER, and VISSIM does so at 8.1 s, so the difference is 0.1 s. The offset varies between 0 and −0.2 s within
a run (for example, seed 1 alternates between blocks at −1 and blocks at 0, with −2 once at 34.2 s). So this is a sub-tick phase jitter, not
a constant output lag. It probably comes from when the detector sample enters the tick (`det2vap.py` infers
`rear_ends`). This was not resolved here.

**RBC.** It diverges at t = 0.1 s. VISSIM starts with SG2/6 GREEN, and RBC starts with SG4/8 GREEN (the
"first called barrier" in `signalized-comparison.md` §5). It never re-locks: 13–17 VISSIM events have no
RBC counterpart, the paired events are 0.1–166.6 s apart, and in seed 2 all eight SGs agree in only 3 % of
the seconds. The structural differences listed in §5 (leading vs lagging lefts, independent rings, no LPI
stagger) explain it.

## 5. Conclusion and caveats

- STATUS.md §3 asks which of the two matches. **VAP matches** (≥ 97.6 % of seconds with all 8 SGs equal,
  every event within 0.2 s). **RBC does not** (3–24 %). Treat `vap_runtime.rs` as the Project1 reference
  engine. RBC stays a generic NEMA stand-in.
- The RBC phase mapping exists only in the Python runner. No Rust equivalent was found. A different mapping
  could score better, but it would still lack the VAP's LPI and lagging-left logic.
- The detector input is replayed open loop: the vehicles do not react to the Rust signals. This is the
  right test for controller logic. It is not a closed-loop test.
- Three seeds, 330 s each. This comparison does not exercise VAP shortcuts 4–5 in `signalized-comparison.md` §5.
- These results are for HEAD `744597e5a`, built into the 10:32 binary. At 10:38, uncommitted staged edits by
  another session appeared in this worktree: `vap_runtime.rs` (the first tick no longer advances the
  display timers) and `run_signalized.py`. The binary was rebuilt with them, but these numbers do not
  include them. That edit targets the −1-tick offset in §4. Re-run `drive.py` after it lands.
