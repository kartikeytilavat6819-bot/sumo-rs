# Signals-on link speed / flow: VISSIM vs SUMO closed-loop replay

Date: 2026-12-02. Closes the gap in STATUS.md 2 and 4: link-level comparison of signals-on SUMO (replayed
VISSIM departures, `sig_stop.net.xml`, true-scale net, 0.1 s steps) against `sigon_seed{1,2,3}_traj.csv`.
No repo edits; scripts in `%TEMP%\opencode\sig_replay\`.

**Pooled link speed MAE: 0.82 mph** (mean of |SUMO - VISSIM| over 8 links x 3 seeds; per seed 0.50 / 0.94 / 1.03).
This number is small only because both sides crawl (VISSIM link means 1.5-3.0 mph): the links are the last
18-35 m before the stop line. The flow metrics are far worse: **SUMO serves 220 vehicles vs VISSIM 354 over
the 8 links x 3 seeds (0.62x)**, served/cycle 0.55x, mean stops/vehicle 1.29x, mean queue at end of red 0.62x.

## Worst two links (by speed MAE) and cause

| link | MAE mph | mean V / S mph |
|---|---|---|
| 20 NBL | 2.29 | 1.64 / 3.93 |
| 15 SBL | 1.11 | 1.97 / 3.08 |

Both are low-volume left turns (3-10 vehicles per seed), so one car decides the mean. In seeds 2-3 the SUMO
NBL cars arrive during green and cross at 4-6 mph (stops/veh 0.7 vs VISSIM 1.0) where VISSIM cars stop
(seed 3: 5.7 vs 1.7 mph). Discharge headway at the stop line is 4.9 s (SUMO) vs 2.7 s (VISSIM) for 20 and
5.4 vs 2.8 s for 15.

**Dominant cause across all links is discharge headway, not stop-line position.** Stop-line position was
already fixed (`signalized_replay_stopline.md`). Mean crossing headway inside one green (crossings < 6 s apart):

| edge | V hw s (n) | S hw s (n) | V feed s | S feed s | V max pos m | stop line m |
|---|---|---|---|---|---|---|
| 19 WBL | 2.53 (15) | 5.15 (4) | 1.7 | 3.7 | 25.1 | 23.9 |
| 2 EBT | 2.15 (66) | 4.40 (32) | 10.9 | 18.6 | 21.4 | 18.2 |
| 15 SBL | 2.84 (7) | 5.40 (4) | 0.9 | 1.2 | 25.0 | 22.0 |
| 17 NBT | 2.84 (61) | 4.04 (38) | 3.9 | 8.1 | 37.0 | 33.7 |
| 3 EBL | 3.70 (1) | 5.75 (2) | 1.9 | 4.2 | 22.7 | 19.0 |
| 18 WBT | 2.33 (54) | 3.88 (29) | 4.1 | 5.2 | 25.8 | 23.7 |
| 20 NBL | 2.73 (3) | 4.88 (4) | 1.2 | 2.9 | 36.4 | 34.7 |
| 16 SBT | 2.44 (57) | 4.55 (20) | 3.1 | 4.7 | 25.3 | 22.3 |

SUMO discharges at 3.9-5.8 s per vehicle, VISSIM at 2.2-3.7 s (1.6-2.0x). The through links lose the
most vehicles (SBT 25/12, EBT 27/12, WBT 23/14, NBT 20/13 served, seed 1). Fewer cars reach the stop line
too: tracing SBT veh 33 (seed 1), SUMO leaves edge 6 at 106.6 s and waits ~50 s on junction lane `:5_0`
(156.7 s) while VISSIM is on link 16 at 106.4 s. The junction/stub storage upstream of the 22 m stub
spills back, so "feed" time into the link is 1.5-2x VISSIM's. This agrees with the 3.8-5.1 s vs 1.9-3.0 s
impulse headways in `signalized_replay_stopline.md` section 3.

"feed" = mean time from the last sample on the upstream real edge to the first sample on the link
(approximate; vehicles that start the run inside the junction are skipped).

## Definitions (per link = the 8 signalised edges, window 30.1-330.1 s, 0.1 s samples)

- Samples: VISSIM traj rows (veh_type 300 buses dropped, `pos` ft -> m, speed mph -> m/s) and SUMO FCD
  (`pt_*` dropped), both restricted to the link and `pos <= stop-line length` (the trimmed `sig_stop` lane length).
- speed_mph: mean over all samples. served: vehicles whose first sample after the link (pos <= stop line)
  is another link/internal lane or pos beyond the line, time in window. cycles: red/other -> GREEN onsets of
  the link's SG in each source's own signal trace (VISSIM `sigon_seed*_sg.csv`, SUMO `tls.xml`; SUMO has
  4-5 vs VISSIM 3-4 per link, consistent with the replay's 0.35/0.22/0.50 all-8 agreement).
  served_cyc = served / cycles.
- stops_veh: entries into standing (v < 0.1 m/s) per vehicle seen on the link. q_veh / q_m: vehicles
  standing (v < 0.1) on the link at the tick before each green onset, and stop line minus rearmost standing
  vehicle's pos, averaged over onsets. Queues are truncated to the stub (18-35 m), so q_m cannot exceed it.
- n: distinct vehicles seen on the link.

## Table (link x seed x metric)

| link (SG) | seed | metric | VISSIM | SUMO | diff |
|---|---|---|---|---|---|
| 2 EBT | 1 | speed_mph | 1.81 | 1.16 | -0.65 |
| 2 EBT | 1 | served | 27.00 | 12.00 | -15.00 |
| 2 EBT | 1 | cycles | 4.00 | 5.00 | +1.00 |
| 2 EBT | 1 | served_cyc | 6.75 | 2.40 | -4.35 |
| 2 EBT | 1 | stops_veh | 0.41 | 0.79 | +0.38 |
| 2 EBT | 1 | q_veh | 2.75 | 1.80 | -0.95 |
| 2 EBT | 1 | q_m | 12.19 | 9.61 | -2.58 |
| 2 EBT | 1 | n | 27.00 | 14.00 | -13.00 |
| 2 EBT | 2 | speed_mph | 1.95 | 1.52 | -0.43 |
| 2 EBT | 2 | served | 27.00 | 17.00 | -10.00 |
| 2 EBT | 2 | cycles | 4.00 | 4.00 | +0.00 |
| 2 EBT | 2 | served_cyc | 6.75 | 4.25 | -2.50 |
| 2 EBT | 2 | stops_veh | 0.43 | 0.50 | +0.07 |
| 2 EBT | 2 | q_veh | 3.00 | 2.00 | -1.00 |
| 2 EBT | 2 | q_m | 14.32 | 11.46 | -2.86 |
| 2 EBT | 2 | n | 28.00 | 18.00 | -10.00 |
| 2 EBT | 3 | speed_mph | 1.84 | 1.47 | -0.37 |
| 2 EBT | 3 | served | 25.00 | 16.00 | -9.00 |
| 2 EBT | 3 | cycles | 4.00 | 4.00 | +0.00 |
| 2 EBT | 3 | served_cyc | 6.25 | 4.00 | -2.25 |
| 2 EBT | 3 | stops_veh | 0.40 | 0.44 | +0.04 |
| 2 EBT | 3 | q_veh | 2.50 | 1.50 | -1.00 |
| 2 EBT | 3 | q_m | 10.71 | 6.12 | -4.60 |
| 2 EBT | 3 | n | 25.00 | 18.00 | -7.00 |
| 3 EBL | 1 | speed_mph | 1.57 | 1.19 | -0.38 |
| 3 EBL | 1 | served | 3.00 | 2.00 | -1.00 |
| 3 EBL | 1 | cycles | 3.00 | 3.00 | +0.00 |
| 3 EBL | 1 | served_cyc | 1.00 | 0.67 | -0.33 |
| 3 EBL | 1 | stops_veh | 0.67 | 1.00 | +0.33 |
| 3 EBL | 1 | q_veh | 0.67 | 0.67 | +0.00 |
| 3 EBL | 1 | q_m | 0.63 | 0.67 | +0.04 |
| 3 EBL | 1 | n | 3.00 | 2.00 | -1.00 |
| 3 EBL | 2 | speed_mph | 1.32 | 1.74 | +0.42 |
| 3 EBL | 2 | served | 3.00 | 3.00 | +0.00 |
| 3 EBL | 2 | cycles | 3.00 | 4.00 | +1.00 |
| 3 EBL | 2 | served_cyc | 1.00 | 0.75 | -0.25 |
| 3 EBL | 2 | stops_veh | 1.00 | 0.33 | -0.67 |
| 3 EBL | 2 | q_veh | 1.00 | 0.25 | -0.75 |
| 3 EBL | 2 | q_m | 1.10 | 0.25 | -0.85 |
| 3 EBL | 2 | n | 4.00 | 3.00 | -1.00 |
| 3 EBL | 3 | speed_mph | 2.88 | 3.56 | +0.69 |
| 3 EBL | 3 | served | 4.00 | 2.00 | -2.00 |
| 3 EBL | 3 | cycles | 3.00 | 4.00 | +1.00 |
| 3 EBL | 3 | served_cyc | 1.33 | 0.50 | -0.83 |
| 3 EBL | 3 | stops_veh | 0.75 | 0.50 | -0.25 |
| 3 EBL | 3 | q_veh | 1.00 | 0.25 | -0.75 |
| 3 EBL | 3 | q_m | 1.03 | 0.25 | -0.78 |
| 3 EBL | 3 | n | 4.00 | 2.00 | -2.00 |
| 15 SBL | 1 | speed_mph | 1.88 | 2.13 | +0.24 |
| 15 SBL | 1 | served | 8.00 | 7.00 | -1.00 |
| 15 SBL | 1 | cycles | 4.00 | 5.00 | +1.00 |
| 15 SBL | 1 | served_cyc | 2.00 | 1.40 | -0.60 |
| 15 SBL | 1 | stops_veh | 0.90 | 0.43 | -0.47 |
| 15 SBL | 1 | q_veh | 2.00 | 0.60 | -1.40 |
| 15 SBL | 1 | q_m | 10.43 | 0.60 | -9.83 |
| 15 SBL | 1 | n | 10.00 | 7.00 | -3.00 |
| 15 SBL | 2 | speed_mph | 2.37 | 5.02 | +2.65 |
| 15 SBL | 2 | served | 4.00 | 4.00 | +0.00 |
| 15 SBL | 2 | cycles | 4.00 | 4.00 | +0.00 |
| 15 SBL | 2 | served_cyc | 1.00 | 1.00 | +0.00 |
| 15 SBL | 2 | stops_veh | 1.00 | 0.75 | -0.25 |
| 15 SBL | 2 | q_veh | 1.00 | 0.75 | -0.25 |
| 15 SBL | 2 | q_m | 2.23 | 0.75 | -1.48 |
| 15 SBL | 2 | n | 5.00 | 4.00 | -1.00 |
| 15 SBL | 3 | speed_mph | 1.67 | 2.09 | +0.42 |
| 15 SBL | 3 | served | 5.00 | 3.00 | -2.00 |
| 15 SBL | 3 | cycles | 4.00 | 3.00 | -1.00 |
| 15 SBL | 3 | served_cyc | 1.25 | 1.00 | -0.25 |
| 15 SBL | 3 | stops_veh | 0.83 | 0.67 | -0.17 |
| 15 SBL | 3 | q_veh | 1.00 | 0.67 | -0.33 |
| 15 SBL | 3 | q_m | 2.32 | 0.67 | -1.66 |
| 15 SBL | 3 | n | 6.00 | 3.00 | -3.00 |
| 16 SBT | 1 | speed_mph | 1.79 | 1.62 | -0.18 |
| 16 SBT | 1 | served | 25.00 | 12.00 | -13.00 |
| 16 SBT | 1 | cycles | 3.00 | 4.00 | +1.00 |
| 16 SBT | 1 | served_cyc | 8.33 | 3.00 | -5.33 |
| 16 SBT | 1 | stops_veh | 0.62 | 0.86 | +0.24 |
| 16 SBT | 1 | q_veh | 3.00 | 2.00 | -1.00 |
| 16 SBT | 1 | q_m | 14.31 | 11.71 | -2.60 |
| 16 SBT | 1 | n | 29.00 | 14.00 | -15.00 |
| 16 SBT | 2 | speed_mph | 2.19 | 1.69 | -0.49 |
| 16 SBT | 2 | served | 27.00 | 13.00 | -14.00 |
| 16 SBT | 2 | cycles | 3.00 | 3.00 | +0.00 |
| 16 SBT | 2 | served_cyc | 9.00 | 4.33 | -4.67 |
| 16 SBT | 2 | stops_veh | 0.48 | 0.67 | +0.18 |
| 16 SBT | 2 | q_veh | 3.33 | 2.33 | -1.00 |
| 16 SBT | 2 | q_m | 20.51 | 20.66 | +0.15 |
| 16 SBT | 2 | n | 31.00 | 15.00 | -16.00 |
| 16 SBT | 3 | speed_mph | 2.58 | 1.20 | -1.38 |
| 16 SBT | 3 | served | 18.00 | 10.00 | -8.00 |
| 16 SBT | 3 | cycles | 3.00 | 4.00 | +1.00 |
| 16 SBT | 3 | served_cyc | 6.00 | 2.50 | -3.50 |
| 16 SBT | 3 | stops_veh | 0.55 | 1.64 | +1.09 |
| 16 SBT | 3 | q_veh | 2.67 | 2.00 | -0.67 |
| 16 SBT | 3 | q_m | 11.22 | 11.23 | +0.01 |
| 16 SBT | 3 | n | 22.00 | 11.00 | -11.00 |
| 17 NBT | 1 | speed_mph | 3.21 | 1.92 | -1.29 |
| 17 NBT | 1 | served | 20.00 | 13.00 | -7.00 |
| 17 NBT | 1 | cycles | 3.00 | 4.00 | +1.00 |
| 17 NBT | 1 | served_cyc | 6.67 | 3.25 | -3.42 |
| 17 NBT | 1 | stops_veh | 0.67 | 3.40 | +2.73 |
| 17 NBT | 1 | q_veh | 3.00 | 2.25 | -0.75 |
| 17 NBT | 1 | q_m | 18.76 | 18.61 | -0.15 |
| 17 NBT | 1 | n | 24.00 | 15.00 | -9.00 |
| 17 NBT | 2 | speed_mph | 3.01 | 2.54 | -0.48 |
| 17 NBT | 2 | served | 23.00 | 19.00 | -4.00 |
| 17 NBT | 2 | cycles | 3.00 | 3.00 | +0.00 |
| 17 NBT | 2 | served_cyc | 7.67 | 6.33 | -1.33 |
| 17 NBT | 2 | stops_veh | 0.50 | 1.00 | +0.50 |
| 17 NBT | 2 | q_veh | 3.67 | 3.00 | -0.67 |
| 17 NBT | 2 | q_m | 23.16 | 27.98 | +4.82 |
| 17 NBT | 2 | n | 24.00 | 22.00 | -2.00 |
| 17 NBT | 3 | speed_mph | 2.85 | 2.55 | -0.30 |
| 17 NBT | 3 | served | 31.00 | 19.00 | -12.00 |
| 17 NBT | 3 | cycles | 3.00 | 4.00 | +1.00 |
| 17 NBT | 3 | served_cyc | 10.33 | 4.75 | -5.58 |
| 17 NBT | 3 | stops_veh | 0.56 | 1.54 | +0.99 |
| 17 NBT | 3 | q_veh | 5.00 | 2.50 | -2.50 |
| 17 NBT | 3 | q_m | 30.01 | 21.53 | -8.48 |
| 17 NBT | 3 | n | 36.00 | 22.00 | -14.00 |
| 18 WBT | 1 | speed_mph | 2.03 | 1.31 | -0.72 |
| 18 WBT | 1 | served | 23.00 | 14.00 | -9.00 |
| 18 WBT | 1 | cycles | 4.00 | 5.00 | +1.00 |
| 18 WBT | 1 | served_cyc | 5.75 | 2.80 | -2.95 |
| 18 WBT | 1 | stops_veh | 0.52 | 1.00 | +0.48 |
| 18 WBT | 1 | q_veh | 3.00 | 2.20 | -0.80 |
| 18 WBT | 1 | q_m | 14.45 | 13.63 | -0.82 |
| 18 WBT | 1 | n | 23.00 | 14.00 | -9.00 |
| 18 WBT | 2 | speed_mph | 1.70 | 1.92 | +0.22 |
| 18 WBT | 2 | served | 20.00 | 12.00 | -8.00 |
| 18 WBT | 2 | cycles | 4.00 | 4.00 | +0.00 |
| 18 WBT | 2 | served_cyc | 5.00 | 3.00 | -2.00 |
| 18 WBT | 2 | stops_veh | 0.48 | 1.00 | +0.52 |
| 18 WBT | 2 | q_veh | 2.50 | 1.75 | -0.75 |
| 18 WBT | 2 | q_m | 13.05 | 11.49 | -1.56 |
| 18 WBT | 2 | n | 21.00 | 13.00 | -8.00 |
| 18 WBT | 3 | speed_mph | 1.84 | 1.62 | -0.22 |
| 18 WBT | 3 | served | 26.00 | 17.00 | -9.00 |
| 18 WBT | 3 | cycles | 4.00 | 4.00 | +0.00 |
| 18 WBT | 3 | served_cyc | 6.50 | 4.25 | -2.25 |
| 18 WBT | 3 | stops_veh | 0.56 | 0.60 | +0.04 |
| 18 WBT | 3 | q_veh | 3.50 | 2.25 | -1.25 |
| 18 WBT | 3 | q_m | 17.30 | 14.34 | -2.96 |
| 18 WBT | 3 | n | 27.00 | 20.00 | -7.00 |
| 19 WBL | 1 | speed_mph | 1.16 | 1.29 | +0.13 |
| 19 WBL | 1 | served | 8.00 | 4.00 | -4.00 |
| 19 WBL | 1 | cycles | 3.00 | 3.00 | +0.00 |
| 19 WBL | 1 | served_cyc | 2.67 | 1.33 | -1.33 |
| 19 WBL | 1 | stops_veh | 1.00 | 1.40 | +0.40 |
| 19 WBL | 1 | q_veh | 2.33 | 1.67 | -0.67 |
| 19 WBL | 1 | q_m | 9.57 | 8.17 | -1.41 |
| 19 WBL | 1 | n | 10.00 | 5.00 | -5.00 |
| 19 WBL | 2 | speed_mph | 1.23 | 1.56 | +0.34 |
| 19 WBL | 2 | served | 11.00 | 7.00 | -4.00 |
| 19 WBL | 2 | cycles | 3.00 | 4.00 | +1.00 |
| 19 WBL | 2 | served_cyc | 3.67 | 1.75 | -1.92 |
| 19 WBL | 2 | stops_veh | 0.87 | 0.62 | -0.24 |
| 19 WBL | 2 | q_veh | 3.00 | 1.00 | -2.00 |
| 19 WBL | 2 | q_m | 14.01 | 1.00 | -13.01 |
| 19 WBL | 2 | n | 15.00 | 8.00 | -7.00 |
| 19 WBL | 3 | speed_mph | 2.25 | 3.15 | +0.90 |
| 19 WBL | 3 | served | 5.00 | 4.00 | -1.00 |
| 19 WBL | 3 | cycles | 3.00 | 4.00 | +1.00 |
| 19 WBL | 3 | served_cyc | 1.67 | 1.00 | -0.67 |
| 19 WBL | 3 | stops_veh | 0.80 | 0.75 | -0.05 |
| 19 WBL | 3 | q_veh | 1.33 | 0.75 | -0.58 |
| 19 WBL | 3 | q_m | 3.18 | 0.75 | -2.43 |
| 19 WBL | 3 | n | 5.00 | 4.00 | -1.00 |
| 20 NBL | 1 | speed_mph | 1.58 | 1.98 | +0.40 |
| 20 NBL | 1 | served | 5.00 | 5.00 | +0.00 |
| 20 NBL | 1 | cycles | 4.00 | 5.00 | +1.00 |
| 20 NBL | 1 | served_cyc | 1.25 | 1.00 | -0.25 |
| 20 NBL | 1 | stops_veh | 1.00 | 0.60 | -0.40 |
| 20 NBL | 1 | q_veh | 1.25 | 0.60 | -0.65 |
| 20 NBL | 1 | q_m | 5.39 | 2.44 | -2.95 |
| 20 NBL | 1 | n | 6.00 | 5.00 | -1.00 |
| 20 NBL | 2 | speed_mph | 1.66 | 4.16 | +2.50 |
| 20 NBL | 2 | served | 3.00 | 2.00 | -1.00 |
| 20 NBL | 2 | cycles | 4.00 | 4.00 | +0.00 |
| 20 NBL | 2 | served_cyc | 0.75 | 0.50 | -0.25 |
| 20 NBL | 2 | stops_veh | 1.00 | 0.67 | -0.33 |
| 20 NBL | 2 | q_veh | 0.75 | 0.25 | -0.50 |
| 20 NBL | 2 | q_m | 0.74 | 0.25 | -0.49 |
| 20 NBL | 2 | n | 3.00 | 3.00 | +0.00 |
| 20 NBL | 3 | speed_mph | 1.67 | 5.65 | +3.98 |
| 20 NBL | 3 | served | 3.00 | 3.00 | +0.00 |
| 20 NBL | 3 | cycles | 4.00 | 3.00 | -1.00 |
| 20 NBL | 3 | served_cyc | 0.75 | 1.00 | +0.25 |
| 20 NBL | 3 | stops_veh | 1.00 | 0.67 | -0.33 |
| 20 NBL | 3 | q_veh | 0.75 | 0.67 | -0.08 |
| 20 NBL | 3 | q_m | 0.71 | 0.67 | -0.04 |
| 20 NBL | 3 | n | 3.00 | 3.00 | +0.00 |

## Repro

```
cd %TEMP%\opencode\sig_replay
export NETF=sig_stop.net.xml
python replay_fcd.py 1 2 3     # replay_stop.py with TAG _sigfcd and --fcd-output; reproduces all-8 .352/.221/.503
python link_metrics.py 1 2 3 > link_metrics.txt     # table, link_metrics.csv, pooled MAE
python link_diag.py                                  # headway / feed table
```

## Not done / risks

- Only 3 seeds and 300 s; left-turn links have 3-10 vehicles so their speed MAE is noise-dominated.
- Cycle counts come from each source's own trace, and the replayed SG diverges (all-8 .22-.50), so
  served/cycle mixes signal timing differences with discharge differences; the served totals (354 vs 220)
  are not affected by that.
- Not checked: why the SUMO headway is ~1.7x (car-following parameters at start-up vs `vissimCar`
  tau/accel; `link7_yielding.md` and the VAP timing reports are the places to look). No fix attempted.
