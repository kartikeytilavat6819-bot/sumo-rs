# Project1 headway and gap comparison: VISSIM 2025 vs SUMO-rs (signals off, seeds 1–3)

Date: 2026-12-02. This is measurement only. Nothing was tuned, no Rust was edited, and nothing was committed.
It follows on from `trajectory_comparison.md`.

## Setup

- **VISSIM:** `%TEMP%\opencode\vissim_ref\nosig_seed{1,2,3}_traj.csv` (0.1 s rows, t = 30.1–330). `pos` is in ft,
  `speed` in mph, and `x/y` (front coordinate) in m.
- **SUMO, two runs.** Both use the same frozen `traj_cmp\sumo.exe`, the same demand (`traj_cmp\run.rou.xml`: four `flow`s,
  351/336/384/426 veh/h, `end=330`, single `vissimCar` vType with only `vissimW74=true`) and the same seeds 1–3, with
  `--step-length 0.1`:
  - **ft:** the existing `traj_cmp\fcd_seed{N}.xml`. It was run on the 0.3048×-scaled net, which is now saved as
    `project1_sumo\Project1_ft_scaled.net.xml`.
  - **m:** a new run in `headway_cmp\fcd_m_seed{N}.xml` on the re-imported, correctly scaled `project1_sumo\Project1.net.xml`
    (10:56 import; for example, edge 13 is 103.50 m where it used to be 31.55 m). Collision warnings: 0/5/3 for seeds 1/2/3,
    all at merges (`11_0`, `4_0`, `7_0`, `14_0`). The ft net had 0.
- **Script:** `%TEMP%\opencode\headway_cmp\headway.py [ft|m]` (stdlib only). Output is in `out_ft.txt` and `out_m.txt`.
- **Headway definitions:**
  - **Entry:** the gap between successive first appearances on each entry link.
  - **Mid-link (cross-section):** the interpolated passage time at half of each (link, lane) present in both sims,
    restricted to t ∈ [30.1, 330].
  - **Steady following:** the follower and the nearest vehicle ahead are found from `x/y`. The leader must be within
    100 m along the follower's heading (taken over the last 1 s), within 1.2 m laterally, and heading within 20°. This
    keeps pairs that straddle link/connector boundaries. Samples are taken every 0.5 s and kept when |Δv| < 1 m/s,
    the gross (front-to-front) spacing is < 60 m, and v > 3 m/s. THW = spacing / v_follower.

## 1. Headway distributions [s], pooled over seeds 1–3

| | n | mean | sd | p5 | p10 | p50 | p90 | p95 | min |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| entry, VISSIM | 392 | 8.81 | 8.46 | 1.30 | 1.40 | 5.70 | 19.50 | 27.32 | 0.00¹ |
| entry, SUMO | 396 | 9.61 | **0.88** | 8.40 | 8.40 | 9.40 | 10.70 | 10.70 | **8.40** |
| mid-link, VISSIM | 1636 | 10.07 | 12.74 | 1.47 | 1.73 | 5.91 | 21.43 | 29.80 | 0.84 |
| mid-link, SUMO ft net | 1574 | 10.54 | 9.55 | 3.54 | 4.14 | 9.34 | 16.88 | 21.98 | 1.54 |
| mid-link, VISSIM (keys common with m net) | 1740 | 9.96 | 12.50 | 1.46 | 1.70 | 5.88 | 21.36 | 29.68 | 0.84 |
| mid-link, SUMO m net | 1675 | 10.46 | 9.23 | 2.94 | 3.97 | 9.46 | 13.78 | 21.24 | 0.78 |
| steady-following THW, VISSIM | 2925 | 2.14 | 0.74 | 1.24 | 1.32 | 2.01 | 3.16 | 3.54 | 0.47 |
| steady-following THW, SUMO ft net | 19 | 4.41 | 1.32 | 2.22 | 2.94 | 4.73 | 6.09 | 6.43 | 2.06 |
| steady-following THW, SUMO m net | 188 | 2.43 | 0.86 | 0.92 | 1.19 | 2.33 | 3.59 | 3.74 | 0.17² |

¹ Two vehicles entering in the same 0.1 s step on different lanes of a two-lane entry link.
² Below 0.5 s these are cut-ins at merges, and some are the collision cases listed above. They are not steady following.

**Following spacing by speed (gross, front-to-front) [m]:**

| speed bin | VISSIM n | VISSIM p10 / p50 | VISSIM THW p50 | SUMO m n | SUMO m p10 / p50 | SUMO m THW p50 |
|---|---:|---|---:|---:|---|---:|
| 6–9 m/s | 746 | 11.5 / 18.2 | 2.30 | 0 | – | – |
| 9–12 m/s | 410 | 14.3 / 20.2 | 2.02 | 10 | 11.0 / 19.9 | 1.78 |
| **12–15 m/s** | 1212 | **17.2 / 22.9** | **1.66** | 106 | **20.3 / 28.1** | **2.06** |
| 15–20 m/s | 251 | 19.4 / 26.7 | 1.69 | 72 | 19.1 / 47.9 | 2.99 |

VISSIM's standstill gross spacing (both vehicles below 0.1 m/s) is a median of 6.67 m (n = 2226). That equals L + ax for L ≈ 4.7 m
with ax = 2. The SUMO ft net has 7.55 m (n = 39), which is SUMO's myAX = L + 1 + 2·security = 7.0 m plus braking slack.
The m net has no standstill pairs in the sample.

## 2. By link

**Mid-link headways (m net vs VISSIM), sd and p10 [s]:**

| link group | links | VISSIM sd / p10 | SUMO sd / p10 |
|---|---|---|---|
| entry links and their direct successors | 5, 8, 9, 10, 13, 23; 2, 6, 17 | 7.6–10.6 / 1.5–2.3 | **0.1–2.7 / 7.0–10.6** |
| downstream of merges | 4, 11, 12, 21, 7, 22, 14 | 5.4–16.0 / 1.4–2.7 | 3.7–11.9 / 2.2–6.6 |
| low-volume turns | 3, 15, 19, 20 | similar (n < 35) | similar |

Mean headways agree per link within about 20 % on most links. The exceptions are:

- **Links 8, 9 and 10 (the link-10 entry chain):** VISSIM carries about 28 % more vehicles (n 100–104 vs 81). That is about 415 veh/h,
  against the 336 veh/h in `run.rou.xml`, so the input volume differs; this was not investigated.
- **Links 14 and 18:** SUMO's mean is higher by about 5 s because route splits are drawn independently. The **short-headway deficit is uniform on every entry-fed link**: SUMO has no headway below
7 s there. It only shrinks downstream of merges, where two regular streams interleave (link 21: SUMO p5 2.38 vs VISSIM 2.53).

**Steady-following THW per follower link, p50 [s] (m net):** link 4 1.41 vs 2.16, 7 2.99 vs 2.19, 11 3.20 vs 1.89,
12 2.37 vs 2.31, 14 2.18 vs 2.42, 22 2.90 vs 2.25. Excluding link 4, where merge cut-ins dominate (n = 33), SUMO follows
0.6–1.3 s looser on the long links where platoons settle (7, 11, 22). That is consistent across links, not a local effect.

## 3. Which term sets the headway scale

There are two separate controls:

**(a) The arrival process, which dominates the cross-section distribution.** SUMO `flow` + `vehsPerHour` inserts at a fixed
period (3600/351 = 10.26 s on link 13: the measured sd is 0.14 s). VISSIM generates Poisson arrivals: the entry sd of 8.46 s ≈ the mean.
That accounts for the sd (9.2 vs 12.5 s), for p10 (4.0 vs 1.7 s) and for the 8.4 s minimum. The fix is in demand, not in the car-following model: SUMO's
`<flow probability=...>` (Bernoulli per step, approximately Poisson) or `insertionChecks`/random depart offsets are the SUMO-side
equivalents. No W74 parameter can change it.

**(b) The car-following distance, which shows in the steady-following spacing.** In this vType only `vissimW74=true` is
set. `vissimW74Full` and `vissimW74FullModel` are off, so `MSCFModel_Wiedemann::follow_speed`
(`mscf_model_wiedemann.rs:324`) falls through to SUMO's own `v()` (line 830). The W74 parameters `w74ax`/`w74bxAdd`/
`w74bxMult` only reach `get_secure_gap` (insertion and lane-change safety, line 573), **not the following distance**. The
following scale is set by SUMO's Wiedemann `security` (cfParam `security`, default 0.5):

- ABX = myAX + (1 + 7·security)·√v, with myAX = L + 1 + 2·security (gross), and
- SDX = myAX + (2 − estimation)·(1 + 7·security)·√v.

At security = 0.5 and L = 5 this gives a √v coefficient of 4.5, so ABX/SDX at 14 m/s = 23.8 / 32.3 m and the band midpoint = 28.0 m.
SUMO measured 28.1 m.

The VISSIM W74 counterpart is ABX = L + ax + (bxAdd + bxMult·z)·√v. With ax = 2, bxAdd = 2, bxMult = 3 and z̄ = 0.5
(the `.inpx` "Urban (motorized)" behaviour), the coefficient is 3.5. The measured VISSIM effective coefficient is
(22.9 − 6.67)/√14.0 = 4.32, which is 1.23 × 3.5. SUMO's measured effective coefficient is (28.1 − 7.0)/√14.0 = 5.64, which is 1.25 × 4.5. Both
models therefore sit about 1.24× into their following band, and the difference is in the √v coefficient itself.

**Value required to match (reported, not applied):** set SUMO's 1 + 7·security equal to W74's bxAdd + bxMult·z̄ = 3.5.
That gives **security ≈ 0.36**. Solving the full gross spacing at 14 m/s (6 + 2s + 1.25·(1 + 7s)·√14 = 22.9) gives security = 0.35, and
the formula then predicts 22.8 m. Physically, the speed-dependent safety distance shrinks from 4.5·√v to 3.5·√v m (about −3.9 m at
14 m/s), while the standstill net gap stays at 1 + 2s ≈ 1.7 m against VISSIM's ax = 2 m. The other route is to switch
the vType to `vissimW74Full`/`FullModel`, where `desired_distance` (`desired_distance.rs:11`) already uses the W74 √v form
with 2 + 3·z. That path was not measured here.

The ft net is not usable for (b): only 19 following samples exist there. Links of 3–36 m rarely contain a settled pair.

## 4. Geometry error or car-following difference?

- **Cross-section headways: neither. The cause is the demand process.** Rerunning on the correctly scaled net changes the SUMO
  mid-link distribution very little (mean 10.54 → 10.46, sd 9.55 → 9.23, p50 9.34 → 9.46, p10 4.14 → 3.97). The gap to VISSIM
  (sd 12.5, p10 1.7) stays. The entry headways are identical on both nets (sd 0.88, min 8.4). The 3.28× geometry
  error does not explain the headway difference. It only lowered the mid-link minimum (1.54 → 0.78 s) by letting merges
  form short gaps on links long enough to hold them.
- **Steady-following gap: a car-following difference.** Spacing at equal speed does not depend on link length (both are measured
  in m from `x/y`). On the corrected net, SUMO still keeps +5.2 m (+23 %) more gross spacing at 12–15 m/s (THW 2.06 vs
  1.66 s), and the factor matches the ratio of √v coefficients 4.5/3.5 = 1.29. The geometry error only hid this, because on the
  ft net almost no following pairs formed.

## Not done

- Applying `security`, the flow `probability`, or the `vissimW74Full*` flags. No tuning was done, by request.
- Vehicle-length mix: VISSIM uses types 100/190/200/300 with mixed lengths, so L ≈ 4.7 m is inferred from standstill spacing
  and is not read from the model.
- The SUMO m-net sample is small (188 steady-following samples vs 2925). The ±0.1 uncertainty on the required `security` comes
  from the 12–15 m/s bin alone.
