# Queue discharge: start-up per queue position and green headway, VISSIM vs SUMO

Date: 2026-12-02. Follow-up to `signalized_replay.md` §3 point 4. **Measurement only: no Rust edits, so nothing to
test or commit. The 0.6 s / 25 % target is missed and I did not change the code, because the decompile gives no
support for a change (§4).**

## 1. Method

- VISSIM: `vissim_ref\sigon_seed{1,2}_traj.csv` (pos in ft, speed in mph, 0.1 s; seed 3 only in the headway row).
  SUMO: replay run from `signalized_replay.md` (`sig_replay\sumo.exe`, `sig.net.xml`, `replay_s{1,2}.rou.xml`, `add01.xml`,
  `--step-length 0.1 --end 330.1`, `--fcd-output`). Seeds 1–2, t ≥ 30.1 s, PT buses excluded.
  Scratch: `sig_replay\qd\` (`meas.py` for both sources, `run.sh` for the SUMO runs, `before\` and `before_fm\` outputs).
- Two SUMO variants. **Secure-gap** = the replay vType as is (`vissimW74=true`: W74 parameters only reach `get_secure_gap`
  and the following band; following itself is SUMO's C++ `_v`). **FullModel** = the same plus `vissimW74FullModel=true`.
- Queue event: a car on one of the 8 signal-approach lanes (links 15–20, 2, 3) that stands (< 0.1 m/s) for at least
  2 s and then exceeds 0.3 m/s. The car whose start is first on its lane is position 1. Position k is the k-th standing car
  behind it (standing at that moment, front-to-front ≤ 12 m). Delay = own start − position 1's start.
  Acceleration = (v(start + 4 s) − v(start)) / 4 s.
- Green discharge headway: gaps between consecutive impulses on loops 21/41/61/81 (SG 2/4/6/8) that are < 8 s apart and lie
  entirely inside the SG's green. SUMO impulses are the `nVehEntered` ticks of `add01.xml` (time = interval end).

## 2. Per-position table (n, median start delay in s, median 4 s acceleration in m/s²)

| pos | VISSIM n / delay / accel | SUMO secure-gap n / delay / accel | SUMO FullModel n / delay / accel |
|---|---|---|---|
| 1 | 49 / 0.00 / 2.03 | 52 / 0.00 / 2.60 | 60 / 0.00 / 1.61 |
| 2 | 34 / 1.20 / 1.94 | 22 / 1.10 / **1.20** | 30 / 2.70 / 1.41 |
| 3 | 26 / 2.40 / 1.97 | 9 / 2.90 / **0.47** | 11 / 5.00 / 1.40 |
| 4 | 11 / 3.60 / 1.90 | 1 / 5.30 / 0.43 | 1 / 6.60 / 1.30 |
| 5 | 2 / 4.70 / 1.15 | 0 | 0 |

VISSIM discharges at about 1.2 s per position and about 1.95 m/s² for every position. In secure-gap mode, the 2nd
car gets 0.62 of VISSIM's median acceleration and the 3rd gets 0.24. In FullModel mode, the 2nd–3rd cars reach 0.7 of
VISSIM's acceleration, but start 1.5–2.6 s late. Positions 4–5 have n ≤ 2 in SUMO, so they are not usable: SUMO queues
rarely reach 4 cars because they clear too slowly to refill.

## 3. Green discharge headway (s)

| | n | median | p10 | p90 |
|---|---|---|---|---|
| VISSIM seeds 1–2 | 138 | **2.20** | 1.60 | 3.70 |
| VISSIM seed 3 | 64 | 2.20 | 1.63 | 3.48 |
| SUMO secure-gap, seeds 1–2 (before) | 52 | **4.10** | 3.41 | 5.19 |
| SUMO FullModel, seeds 1–2 (before) | 50 | **4.25** | 3.19 | 5.62 |
| SUMO, after | unchanged: no code change | | | |

Per seed: VISSIM 2.10 / 2.20 (median), SUMO secure-gap 4.05 / 4.25. Target: SUMO median within 0.6 s of VISSIM.
Actual gap +1.9 s (secure-gap) and +2.05 s (FullModel). **Not met**. The SUMO counts are also about 2.5x lower, which
is the other face of the same effect (fewer cars discharged per green).

## 4. Which term keeps the 2nd/3rd car at about 0.5 m/s²

It is not in `crates/vissim_w74/src`. It is SUMO's own `MSCFModel_Wiedemann::fullspeed`, ported faithfully at
`mscf_model_wiedemann.rs:855`:

`accel = dx <= 2*abx ? MIN2(myMinAccel, bmax*(dx-abx)/abx) : bmax`, with `myMinAccel = 0.2*myAccel` (line 249) = 0.52 m/s²
at the default accel 2.6. The queue spacing makes the condition true. FCD seed 1, `v19_46.9` behind `v18_45.7` on `18_0`,
t = 95.5–99.5 s: front-to-front gap dx = 11.2 → 19.4 m while `abx = L + ax + 3.5 sqrt(v)` (L = 5 m default length, ax = 2 m)
is 8.3 → 11.3 m. So dx stays below 2·abx (16.6 → 22.6 m) for the first 4 s, and the car accelerates at 0.1, 0.2, 0.3 and
then 0.5 m/s² (0.52 cap). The 2nd car sits just outside this regime (dx / abx is larger), so it gets 1.2. `following()` (±`myMinAccel`
while dx < sdx) adds to this. The leader has no predecessor, so it takes the free-flow path (2.6 m/s²). This matches
`links_15_16.md` §2.

FullModel: `decide_sumo_step` → `step`/`slot13` is used, with the state vector built by `vissim_sumo_input`. The 2.5 s per
position delay comes from that mapping (`state = [gap+L, dv, safe_gap, dt, 0, vL, gap]`), which the code already marks as an
approximation (`shortcut: SUMO-to-VISSIM state mapping is approximate`).

## 5. Decision: no code change

- The `myMinAccel` cap is original SUMO C++ Wiedemann, which is not W74. In secure-gap mode, W74 only supplies the
  secure gap and the following band, as designed.
- The decompile notes (`acceleration.md`, `accel_callees.md`) give no formula for the W74 follower leaving a queue. They say the
  slot-13/14 state codes and the `ZS` global are unproven and the mapping is not translatable today. A replacement for `fullspeed` or
  `myMinAccel` would be tuned to this one table, not derived from the decompile. Calibration 4/5 and the `accel=3.0`
  test in `links_15_16.md` §3 already showed that a vType value does not move it.
- Nothing changed in `mscf_model_wiedemann.rs` or `crates/vissim_w74/src`, so no unit test was added, and no cargo run
  was needed. `cargo test -p vissim_w74` was not rerun for that reason.

## 6. What would close it

(a) Decompile the W74 free-acceleration / following-state transition for a vehicle with `v ≈ 0` (the `desAccelerationFunction`
at 0 km/h, which is 3.0 m/s², and the exit condition of state codes 2→3/4) and port it as the follower in secure-gap mode.
(b) Fix the FullModel `state` vector in `vissim_sumo_input` so that the 2nd–5th cars do not wait for the leader's gap to double.
Neither can be justified from what is decompiled today.
