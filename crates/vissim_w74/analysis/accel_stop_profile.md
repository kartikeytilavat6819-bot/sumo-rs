# Acceleration and stop-approach profile, VISSIM vs SUMO replay (STATUS.md section 3)

Scripts were not broken; none edited. Both self-tests pass. Seeds 1-3, t 30.1-330 s, buses excluded, 0.1 s rows.
Format everywhere: **VISSIM / SUMO**. a = dv/dt over consecutive 0.1 s rows, binned by mean speed [m/s].
Phase: "follow" = leader on same link+lane within 40 m, else "free" (rows on connectors are in "all" only).
Zero-acceleration samples are excluded from the a>0 / a<0 rows. No samples exist at >20 m/s in either source.

Repro (from repo root):
```
python tools/vissim/accel_profile_oracle.py --self-test
python tools/vissim/accel_profile_oracle.py                 # prints p50/p95 per bin and phase; verdict FAIL (3/5 bins within 25 %)
python tools/vissim/stop_approach_profile.py --self-test
python tools/vissim/stop_approach_profile.py --seeds 1 2 3
```
The mean/p5/p95 tables below came from a scratch script (not committed) that calls `accel_profile_oracle.accel_samples`
on `free_speed_ks.vissim_rows` / `sumo_rows` for seeds 1,2,3 and reports mean, p5, p95 of the positive and negative samples.

## 1. Acceleration (a>0) / deceleration (a<0), mean [p5, p95], m/s^2

### All phases
| bin | n(a>0) V/S | a>0 mean V/S | a>0 p5 V/S | a>0 p95 V/S | n(a<0) V/S | a<0 mean V/S | a<0 p5 V/S | a<0 p95 V/S |
|---|---|---|---|---|---|---|---|---|
| 0-5 | 4807/9005 | 1.362/0.517 | 0.20/0.10 | 2.57/2.10 | 5843/7043 | -1.124/-0.664 | -2.58/-2.29 | -0.03/-0.10 |
| 5-10 | 9734/4936 | 1.788/1.086 | 0.39/0.20 | 2.60/2.20 | 13375/4134 | -1.307/-1.273 | -2.78/-4.50 | -0.04/-0.10 |
| 10-15 | 27576/13172 | 0.637/1.318 | 0.10/0.20 | 2.01/2.20 | 32187/8744 | -0.571/-1.653 | -2.50/-4.50 | -0.02/-0.10 |
| 15-20 | 9473/1477 | 0.206/1.112 | 0.08/0.20 | 0.29/2.20 | 7566/1254 | -0.228/-0.820 | -0.46/-4.40 | -0.02/-0.10 |
| >20 | 0/0 | | | | 0/0 | | | |

### Leader-free
| bin | n(a>0) V/S | a>0 mean | a>0 p5 | a>0 p95 | n(a<0) V/S | a<0 mean | a<0 p5 | a<0 p95 |
|---|---|---|---|---|---|---|---|---|
| 0-5 | 399/1473 | 1.227/0.393 | 0.20/0.10 | 2.31/2.00 | 973/1567 | -1.021/-0.561 | -2.56/-1.60 | -0.01/-0.10 |
| 5-10 | 3677/1853 | 1.830/1.518 | 0.95/0.20 | 2.49/2.20 | 4842/2001 | -1.819/-1.255 | -2.75/-4.50 | -0.07/-0.10 |
| 10-15 | 20583/8905 | 0.684/1.673 | 0.10/0.40 | 2.08/2.20 | 18925/5524 | -0.612/-1.903 | -2.51/-4.50 | -0.04/-0.10 |
| 15-20 | 7886/1035 | 0.211/1.333 | 0.10/0.20 | 0.29/2.20 | 5264/734 | -0.220/-1.035 | -0.36/-4.50 | -0.05/-0.10 |

### Following (leader < 40 m)
| bin | n(a>0) V/S | a>0 mean | a>0 p5 | a>0 p95 | n(a<0) V/S | a<0 mean | a<0 p5 | a<0 p95 |
|---|---|---|---|---|---|---|---|---|
| 0-5 | 933/2475 | 1.647/0.713 | 0.20/0.10 | 2.82/2.20 | 812/1530 | -1.194/-0.877 | -5.60/-4.60 | -0.08/-0.10 |
| 5-10 | 2837/2254 | 1.524/0.874 | 0.19/0.40 | 2.55/2.20 | 5229/961 | -0.506/-0.915 | -2.61/-2.90 | -0.02/-0.10 |
| 10-15 | 3744/2730 | 0.657/0.467 | 0.11/0.10 | 1.86/1.00 | 4822/1620 | -0.441/-0.852 | -2.30/-2.60 | -0.00/-0.10 |
| 15-20 | 409/201 | 0.201/0.415 | 0.08/0.20 | 0.28/0.50 | 423/251 | -0.112/-0.323 | -0.25/-0.50 | -0.00/-0.10 |

Share of exactly-zero samples (all phases, V/S): 0-5 0.59/0.34, 5-10 0.04/0.25, 10-15 0.05/0.58, 15-20 0.04/0.91.
Total samples V/S: 26014/24496, 24109/12122, 62975/52480, 17823/30910.

## 2. Stop approaches (v >5 to <0.5 m/s within 150 m), 3 seeds

| metric | VISSIM | SUMO | S/V |
|---|---|---|---|
| approaches | 412 | 835 | 2.03 |
| p50 brake-start distance [m] | 36.5 | 63.0 | 1.73 |
| p90 brake-start distance [m] | 87.3 | 123.6 | 1.42 |
| p50 mean decel [m/s^2] | 2.36 | 0.25 | 0.11 |
| p90 mean decel [m/s^2] | 2.45 | 0.88 | 0.36 |
| p50 stop gap [m] | 6.74 | 12.99 | 1.93 |
| approaches with a stopped leader | 234 | 383 | 1.64 |

Script verdict: FAIL (brake distance S/V 1.73, decel S/V 0.11, tolerance 0.75-1.25).

## 3. Largest differences

- Largest relative difference by bin/phase: **15-20 m/s, leader-free**. VISSIM a>0 mean 0.211 (p95 0.29) vs SUMO 1.333 (p95 2.20), 6.3x; a<0 mean -0.220 (p5 -0.36) vs -1.035 (p5 -4.50). Caveat: SUMO has 91-93 % exactly-zero samples there (constant speed), so only 1035+734 of 23674 samples are non-zero; the difference is VISSIM micro-noise (|a|<0.3) vs SUMO discrete accel/brake events.
- Largest by weight (n 41k/36k): **10-15 m/s, leader-free**. a>0 mean 0.684/1.673 (2.4x), a<0 mean -0.612/-1.903 (3.1x), p5 -2.51/-4.50.
- Stops: SUMO approaches start braking 1.73x earlier and brake with mean decel 0.25 vs 2.36 m/s^2 (S/V 0.11). That is the main stop-profile gap, and SUMO has 2.03x the approaches (counts are not seed-normalised beyond the same 3 seeds; the 835 includes repeated stop-and-go cycles). The decel metric is sensitive to creep: brake start is "first sample < cruise-1 m/s", so a slow roll-off from cruise gives a low mean decel and long distance.
- Measurement caveat: SUMO FCD speeds are rounded (a is quantised in 0.1 m/s^2 steps; p95 2.20 / p5 -4.50 look like the model's accel/emergency-decel limits), VISSIM speeds come from mph columns. Zero-acceleration handling differs between the two sources, so a>0 means are not directly comparable at cruise speeds.
