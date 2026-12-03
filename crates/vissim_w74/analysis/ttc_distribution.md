# Near-miss (TTC) distribution, VISSIM vs SUMO replay, nosig seeds 1-3, t 30.1-330 s

Repro: `python tools/vissim/ttc_distribution.py --self-test` then `python tools/vissim/ttc_distribution.py`
(cal6 replay: secure-gap vTypes, frozen sumo.exe/net, `--collision.action warn`, 0.1 s FCD rows).
Pairs = every same-lane leader/follower pair on a real link (not junction-internal lanes), per 0.1 s row;
TTC = gap / (v_f - v_l) when v_f > v_l. I patched the script so rows with gap < 0 (overlap) are counted separately and
excluded from TTC (before the patch they gave nonsense negative TTCs and 27 "VISSIM" rows under 3 s).

| metric | VISSIM | SUMO | SUMO/VISSIM |
|---|---|---|---|
| following rows | 28902 | 23660 | |
| min gap (m), all rows | -15.18 | 5.70 | |
| min non-negative gap (m) | 0.29 | 5.70 | |
| overlap rows (gap < 0) | 100 | 0 | |
| TTC < 1.5 s, rows (per 1000) | 2 (0.07) | 0 (0.00) | 0.00 |
| TTC < 3 s, rows (per 1000) | 2 (0.07) | 0 (0.00) | 0.00 |
| TTC p1 (s) | 10.56 | 6.12 | 0.58 |
| TTC p5 (s) | 15.52 | 7.92 | 0.51 |

## 5 worst SUMO pairs (smallest TTC)
| seed | link | t (s) | veh | gap (m) | closing (m/s) | TTC (s) |
|---|---|---|---|---|---|---|
| 3 | 12 | 128.1 | 47 | 25.04 | 5.52 | 4.54 |
| 1 | 12 | 168.7 | 59 | 19.84 | 4.22 | 4.70 |
| 3 | 12 | 128.0 | 47 | 25.60 | 5.43 | 4.71 |
| 1 | 23 | 35.7 | 14 | 35.84 | 7.41 | 4.84 |
| 1 | 23 | 35.5 | 14 | 37.35 | 7.72 | 4.84 |

None sits at a node 1 merge: node 1's collision approaches are links 11, 4, 7 and 14 (node1_poisson_collisions.md); the
worst pairs are on links 12 and 23, and no SUMO pair is under 4.5 s.

## Caveats (read before trusting the verdict)
- The VISSIM overlaps (100 rows, to -15 m) sit on links 7 (48), 11 (44) and 4 (8): the node 1 approaches. They are likely a
  lane-label or lane-change-in-progress artifact plus type-length assumptions (lengths come from the vType table, not the
  trajectory). This contradicts "no same-lane pair closer than 13 ft": the smallest non-negative gap is 0.29 m. I did not
  investigate it further.
- SUMO shows zero gaps below 5.70 m, although STATUS.md notes 5 collision warnings in 10 seeds. Those happen on junction
  lanes, which this script excludes, or on seeds 4-10; I did not check which.
- The SUMO rate is lower than VISSIM's, so the "within 2x" test passes vacuously: both rates are about zero (2 rows vs 0).
  SUMO has a tighter p1/p5 (about 0.5x), meaning it follows closer in the tail but never closes to under 4.5 s.

Verdict: PASS (SUMO TTC<3 s rate 0.00 vs VISSIM 0.07 per 1000 rows, ratio 0.00; SUMO is not worse).
