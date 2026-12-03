# VAP open-loop verdict re-run at current HEAD (STATUS.md §1a, §4)

Date: 2026-12-02. **Result: every seed is now 100.0 % (all 8 SGs equal, per second and per tick), every VISSIM
SG event has a counterpart at offset exactly 0 ticks, and there is no divergence tick.**
This beats the target (>= 98.5 %, max offset <= 0.2 s) and replaces the stale 98.5 / 99.1 / 97.6 % claim.

## Setup

Same harness as `vap_vs_rbc_verdict.md`: `%TEMP%\opencode\vap_vs_rbc\drive.py` and `events.py`, same recorded
VISSIM signals-on detector input (`s{1,2,3}_vapdet_sh0.csv`), same 3300 ticks at 10 Hz, same SG state CSVs.
Repo state: HEAD `d42c5e6e2`, which contains `2dbd1f60e`. `src/vap_runtime.rs` was last modified at 12:24, and
`vissim-engine.exe` was rebuilt at HEAD (`cargo build -p vissim_w74 --bin vissim-engine`: up to date, finished
in 0.08 s). No repo files were edited.

## Results (VAP, engine tick n vs VISSIM tick n)

| seed | (a) all-8-SG equal, per second | all-8 per tick (mean of 8 SGs) | (b) VISSIM events with counterpart | (b) offset, max early / late | (c) first diverging tick |
|---|---|---|---|---|---|
| 1 | 100.0 % (330/330) | 1.000 | 92 / 92 (engine also 92) | 0.0 s / 0.0 s | none |
| 2 | 100.0 % | 1.000 | 90 / 90 (engine also 90) | 0.0 s / 0.0 s | none |
| 3 | 100.0 % | 1.000 | 94 / 94 (engine also 94) | 0.0 s / 0.0 s | none |

Per-SG per-second agreement is 1.000 for sg1..sg8 in all three seeds. The longest mismatch run is 0 ticks for
every SG.

## Before / after

| seed | all-8 equal secs, before | after | VISSIM events, before (matched) | after (matched) | offset before (ticks) | offset after (ticks) | first divergence, before | after |
|---|---|---|---|---|---|---|---|---|
| 1 | 98.5 % | **100.0 %** | 92 (92) | 92 (92) | −2: 2, −1: 34, 0: 56 | 0: 92 | t = 8.0 s (SG2/6 AMBER, 0.1 s early) | none |
| 2 | 99.1 % | **100.0 %** | 90 (90) | 90 (90) | −2: 2, −1: 42, 0: 46 | 0: 90 | t = 8.0 s | none |
| 3 | 97.6 % | **100.0 %** | 94 (94) | 94 (94) | −2: 16, −1: 34, 0: 44 | 0: 94 | t = 8.0 s | none |

Commit `2dbd1f60e` (min-green end at 8.1 s, display timers start at the first call) removed the whole early-offset
population: the first event, SG2/6 AMBER, is now at 8.1 s in both VISSIM and Rust. The remaining phase jitter
seen before (0 to −0.2 s) is gone, so the cause was the timer start, not detector `rear_ends` inference as
`vap_vs_rbc_verdict.md` §4 had guessed.

## Reading the `events.py` output

`events.py` still prints `non -1:` lines for every event. Its expected offset is hard-coded to −1 tick, the old
baseline, so every correct event is now listed. The `offsets(ticks) {0: N}` field is the real result.
`drive.py` also prints a `lag1` line (engine tick n vs VISSIM tick n+1). It is a diagnostic from the old offset
hunt: it scores 96.7–98.8 %, with a first difference at tick 80 (SG2 AMBER). Ignore it. The verdict is the `lag0` line.

## Repro

```bash
cd /d/sumo-wt/agent-w74
export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR=/c/Users/karti/sumo-rs-target CARGO_BUILD_JOBS=8
cargo build -p vissim_w74 --bin vissim-engine
cd "$TEMP/opencode/vap_vs_rbc"
python drive.py | grep -E "seed|vap lag0"        # per-second / per-tick agreement, first diff tick
python events.py | grep -E "seed . vap"         # event counts and offsets in ticks
```

Inputs are read from `%TEMP%\opencode\vissim_ref\` and `D:\PROJECT1VISSIM`, both read only.

## Caveats

- Open loop only: the detector input is VISSIM's recorded input and does not react to the Rust signals. This
  tests the controller logic, not a closed-loop run.
- Three seeds, 330 s each. It does not exercise VAP shortcuts 4–5 in `signalized-comparison.md` §5.
- STATUS.md §1a and §4 should now quote 100 / 100 / 100 % and offset 0. I did not edit them (out of scope).
