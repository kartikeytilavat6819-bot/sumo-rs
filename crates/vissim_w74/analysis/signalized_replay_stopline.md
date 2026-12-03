# Signalised replay with the stop line at the VISSIM signal head

Date: 2026-12-02. Follow-up to `signalized_replay.md` §3. No Rust, VAP or repo-script edits; the change is one
step added to the scratch net generator (`%TEMP%\opencode\sig_replay\stopline.py`).

**Verdict: target partly met.** All-8-SG equal-seconds ≥ 50 % holds on seed 3 only (.503); seeds 1 and 2 are
.352 and .221. The stop-line offset is fixed and it removed the SBL-loop divergence on seed 1, but seed 2 diverges
at the same 31.3 s for an unrelated reason.

## 1. Change

`stopline.py` reads `sig.net.xml` and sets `length` of each approach lane of the 8 signalised edges to the
`.inpx` `signalHead pos` (metres), writing `sig_stop.net.xml`. SUMO's TLS stops vehicles at the lane end, so the
stop line is now the VISSIM head. The `shape` is left unchanged (only the stop position matters here). Loop
positions are the `.inpx` ones (`add01.xml`, no `--shift`). `replay.py` takes the net from env `NETF`.

Repro (scratch dir `%TEMP%\opencode\sig_replay\`):
```
python stopline.py
python replay.py 1 2 3                                   # before (sig.net.xml)
NETF=sig_stop.net.xml python replay_stop.py 1 2 3        # after (replay.py with TAG "_stop")
```
Outputs: `before.txt`, `after.txt`, `s{N}_stop_sg_compare.csv`.

## 2. Approaches (m, along the lane)

| SG | edge | VISSIM head | SUMO stop before | SUMO stop after | moved |
|---|---|---|---|---|---|
| 1 WBL | 19 | 23.87 | 26.85 | 23.87 | 2.98 |
| 2 EBT | 2 | 18.23 | 21.31 | 18.23 | 3.08 |
| 3 SBL | 15 | 22.00 | 29.95 | 22.00 | 7.95 |
| 4 NBT | 17 | 33.68 | 37.58 | 33.68 | 3.90 |
| 5 EBL | 3 | 19.03 | 21.28 | 19.03 | 2.25 |
| 6 WBT | 18 | 23.69 | 26.91 | 23.69 | 3.22 |
| 7 NBL | 20 | 34.71 | 37.74 | 34.71 | 3.03 |
| 8 SBT | 16 | 22.32 | 30.01 | 22.32 | 7.69 |

## 3. Sigon replay, seeds 1–3 (same settings as `signalized_replay.md`)

| seed | all 8 equal before → after | tick mean before → after | first tick divergence after | first divergence lasting ≥ 0.5 s, before → after |
|---|---|---|---|---|
| 1 | .167 → **.352** | .663 → .751 | 34.1 s (sg3/7 V RED, S GREEN: 0.1 s lead) | 34.1 → **65.9 s** |
| 2 | .212 → **.221** | .694 → .694 | 31.3 s (sg4/8 V AMBER, S GREEN) | 31.3 → 31.3 s |
| 3 | .315 → **.503** | .752 → .820 | 34.1 s (0.1 s lead) | 68.6 → 68.6 s |

- Target 1a (all-8 ≥ 50 % every seed): **met on seed 3 only.**
- Target 1b (first divergence > 60 s on ≥ 2 of 3): **met** on seeds 1 and 3 (65.9 s, 68.6 s), counting
  only divergences that last ≥ 0.5 s. The 34.1 s one on seeds 1 and 3 is the known 0.1 s all-red jitter
  (VISSIM 1.6 s, SUMO 1.5 s) and does not cascade. By the strict first-tick measure only seed 1 before, nothing after.

Next divergent decisions:
- **Seed 2, 31.3 s:** VISSIM gaps out 4+8, SUMO extends. Detector cause: port 41 (NBT) hit at VISSIM 27.9 s
  vs SUMO 28.4 s, from the early-entry cars whose entry state is unknown (traj starts at 30.1 s). Not a stop-line
  effect; this is why seed 2 did not move.
- **Seeds 1 and 3, 65.9 s / 68.6 s:** SUMO holds 2+6 green longer; the detector cause is slow queue discharge
  (impulse headways 3.8–5.1 s vs VISSIM 1.9–3.0 s on the through ports), as in §3.4 of the baseline report.

## 4. Nosig link MAE (p1demand/run.py)

Not rerun, and unchanged by construction: the nosig harness uses `frozen\net.xml` (unregulated, no TLS) and no
repo file was edited. The stop-line patch only touches the signalised scratch net `sig_stop.net.xml`. If the
patch is moved into `build_scenario.py`, apply it only to the signalised build and rerun the harness.

## 5. Not done / risks

- Patch is outside the repo (scratch generator); nothing was committed or added to `build_scenario.py`.
- Lane `length` was shortened without trimming `shape`, so GUI drawing and any geometry-based lookup of the
  approach lanes (shape length 29.95 vs `length` 22.00) are inconsistent; the simulation only uses `length`.
