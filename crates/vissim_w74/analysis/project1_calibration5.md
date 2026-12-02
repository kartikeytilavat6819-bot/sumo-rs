# Project1 calibration 5: re-run on the length-corrected network

Date: 2026-12-02. Measurement only: no Rust edited, nothing tuned, nothing committed.
Scratch dir: `%TEMP%\opencode\cal5w\` (a second calibration-5 agent was running in `%TEMP%\opencode\cal5\`, so I
kept separate files).

## Bottom line

**Calibration 4 was already on the corrected network, so its numbers stand. Calibration 5 reproduces them bit for bit.**
The brief assumed calibration 4 ran on the 3.28×-short net. It did not: calibration 4's frozen `corr.net.xml` is the
true-scale net (its own "Which network" section says so). The rebuilt net is identical to it apart from the
generation timestamp, the routes and `sumo.exe` are byte-identical, and the 40 runs print the same per-seed
collision, emergency-brake and row counts and the same aggregate files as calibration 4.

## 1. Network check (before starting)

| | lane `1_0` | lane `13_0` | `.inpx` polyline |
|---|---:|---:|---:|
| `Project1.net.xml` in the worktree as found (11:13) | 103.50 m | 103.50 m | 103.50 |
| regenerated (below) | 103.50 m | 103.50 m | 103.50 |
| 3.28×-short net (`Project1_ft_scaled.net.xml`) | 31.55 m | 31.55 m | |

Both links are at true scale (ratio 1.0000; the bug gave 1/3.2808).

## 2. Regeneration

The builder has changed since `network_length_fix.md`. The worktree now has an uncommitted edit to
`ni_importer_vissim.rs` that removes the `unitLenShort` / `length_factor` scaling (matching the C++, which has none).
`build_scenario.py` no longer writes `Project1_metres.inpx`; it imports the original `D:\PROJECT1VISSIM\Project1.inpx`
directly. I ran:

```
python tools\vissim\build_scenario.py --netconvert %TEMP%\opencode\cal5w\netconvert.exe
```

The `netconvert.exe` used is the shared debug build from 11:11 (md5 `f10ab31e…`), which includes the importer fix,
since it imports the `FEET` file at true scale. The output was `inputs: 4, routes emitted: 12, pt vehicles: 2,
unregulated: 1`.

| frozen input (`cal5w\frozen\`) | md5 | vs calibration 4 |
|---|---|---|
| `corr.net.xml` | `a702f2af…` | identical to `cal4\frozen\corr.net.xml` (`1d63771f…`) except line 3 (timestamp) |
| `corr.rou.xml` | `78cca913…` | byte-identical |
| `ft.net.xml` / `ft.rou.xml` (short net, for attribution) | `b50eeb78…` / `a798582e…` | byte-identical |
| `sumo.exe` (debug, 07:24) | `ac7b872a…` | byte-identical |

## 3. Setup

Same as calibration 4, using its script copied with only the paths changed (`cal5w\cal5.py`, `agg5.py`, `split5.py`):
- Seeds 1–10 × {secure-gap `vissimW74=true`, FullModel `+vissimW74FullModel=true`} × {corrected, short} net.
- Command: `-b 0 -e 330 --step-length 0.1 --collision.action warn`. Flows run to `end=330`, plus the 2 PT buses.
- Reference: `vissim_ref\nosig_seed{1,2,3}_traj.csv`, window t = 30.1–330 s.
- Metric: per link and per 0.1 s step where both sims have a vehicle, |SUMO link-mean speed − VISSIM link-mean speed| in
  mph. MAE is taken per link, then averaged over the overlapping links, for all 30 SUMO×VISSIM pairs. Connectors and
  internal lanes are excluded.
- Noise floor (VISSIM seed vs seed, same metric): 4.12 mph.

## 4. Headline (300 s, 10 seeds × 3 VISSIM seeds)

| Net | Model | mean link MAE (sd pairs / sd seeds) | pooled | net speed mph | collisions (runs) | emergency brakes | travel time mean / median |
|---|---|---|---:|---:|---:|---:|---|
| **corrected** | **secure-gap** | **6.89** (0.67 / 0.50) | 6.77 | 26.85 | 57 (10/10) | 132 | 31.2 / 23.4 s |
| **corrected** | **FullModel** | **6.70** (0.58 / 0.40) | 6.53 | 27.79 | 62 (10/10) | 143 | 31.2 / 23.4 s |
| 3.28× short | secure-gap | 8.22 (0.68 / 0.60) | 9.70 | 23.39 | 33 (10/10) | 134 | 9.8 / 7.8 s |
| 3.28× short | FullModel | 7.92 (0.62 / 0.54) | 9.26 | 23.70 | 36 (10/10) | 149 | 9.9 / 7.8 s |
| VISSIM | – | floor 4.12 | 4.38 | 25.01 | – | – | 34.1 / 28.6 s |

Collisions by lane, corrected net: secure `11_0` 38, `4_0` 9, `7_0` 7, `14_0` 3; FullModel `11_0` 39, `7_0` 14, `4_0` 6,
`14_0` 3. These are all lanes leaving unregulated node 1, and they are merge overlaps whichever model runs. Emergency brakes are
mostly on node 1 internal lanes and `11_0`.

## 5. Comparison with calibrations 3 and 4

| | protocol | secure MAE | FM MAE | secure col / EB | FM col / EB |
|---|---|---:|---:|---:|---:|
| calibration 3 | 0–60 s, short net, node 1 priority | 9.50 ± 1.17 | 8.90 ± 0.98 | 0 / 4 | 2 / 17 |
| calibration 4, cal3 protocol, corrected net | 0–60 s | 8.36 ± 0.56 | 8.35 ± 0.59 | 4 / 13 | 4 / 18 |
| calibration 4 | 300 s, corrected net | 6.89 | 6.70 | 57 / 132 | 62 / 143 |
| **calibration 5** | 300 s, corrected net | **6.89** | **6.70** | **57 / 132** | **62 / 143** |
| Δ calibration 5 − 4 | | 0.00 | 0.00 | 0 / 0 | 0 / 0 |

The 60 s row is carried over from calibration 4's `cal3_rerun.py`, not re-run. Its inputs (net, routes, binary) are the
same bytes as here, so the run is deterministic and the numbers apply unchanged. Against calibration 3 the error is down 2.6 mph
(secure) and 2.2 mph (FullModel) on the 300 s protocol. Collisions are up from 0–2 to every run.

## 6. Per-link MAE: corrected vs short net (mph, mean over 30 pairs)

"excess" is corrected MAE minus that link's VISSIM seed-vs-seed floor. "bias" is the SUMO − VISSIM mean link speed on the corrected net.

| Link | short secure | **corr secure** | short FM | **corr FM** | floor | excess (s / FM) | bias (s / FM) | verdict |
|---:|---:|---:|---:|---:|---:|---|---|---|
| 2  | 4.62 | 4.78 | 4.56 | 4.65 | 2.08 | 2.70 / 2.57 | +3.0 / +3.3 | unchanged; desired speed |
| 3  | 8.04 | 8.73 | 8.04 | 7.51 | 2.87 | 5.87 / 4.64 | +2.7 / +3.7 | 2 of 30 pairs overlap |
| 4  | 9.95 | 7.36 | 9.81 | 7.44 | 4.47 | 2.89 / 2.97 | +4.4 / +4.4 | improved; curve speed 17→4, 15→4 left |
| 5  | 16.82 | 5.64 | 13.62 | 4.74 | 2.06 | 3.58 / 2.68 | −1.3 / +1.0 | **mostly fixed by length** (−11 / −9) |
| 6  | 5.66 | 9.35 | 5.67 | 7.54 | 4.87 | 4.48 / 2.67 | −7.9 / −2.0 | worse; approach-queue following |
| 7  | 8.71 | 5.01 | 8.70 | 4.85 | 3.45 | 1.55 / 1.39 | +5.0 / +4.6 | **fixed by length** |
| 8  | 4.55 | 4.45 | 3.26 | 4.09 | 3.36 | 1.09 / 0.72 | +2.4 / +3.2 | unchanged; desired speed |
| 9  | 6.20 | 3.79 | 5.88 | 3.79 | 2.48 | 1.30 / 1.31 | +2.7 / +2.7 | **fixed by length** |
| 10 | 5.60 | 4.26 | 5.56 | 4.26 | 2.03 | 2.22 / 2.23 | +3.5 / +3.5 | improved; desired speed left |
| 11 | 13.36 | 5.90 | 13.33 | 5.91 | 5.82 | 0.08 / 0.09 | +5.1 / +4.9 | **fixed by length (at floor)** |
| 12 | 5.83 | **15.34** | 5.93 | **15.79** | 6.40 | 8.94 / 9.39 | +15.4 / +15.8 | newly exposed: connector 10023 curve speed |
| 13 | 4.07 | 4.56 | 3.97 | 4.56 | 2.32 | 2.24 / 2.25 | +3.0 / +3.0 | unchanged; desired speed |
| 14 | 5.77 | 4.08 | 5.83 | 4.06 | 2.50 | 1.58 / 1.56 | +1.9 / +2.0 | **fixed by length** |
| 15 | 7.22 | 7.40 | 7.19 | 7.97 | 3.13 | 4.27 / 4.84 | +3.7 / +3.0 | 9–10 of 30 pairs; unchanged |
| 16 | 16.67 | 8.98 | 16.56 | 9.19 | 10.00 | −1.02 / −0.81 | −6.2 / −4.9 | **fixed by length (below floor)** |
| 17 | 11.99 | 11.15 | 13.43 | 11.20 | 7.89 | 3.26 / 3.31 | −6.5 / −4.7 | node 1 queue misplaced |
| 18 | 8.65 | 4.48 | 6.76 | 4.16 | 2.28 | 2.21 / 1.88 | +2.1 / +2.6 | **fixed by length** |
| 19 | 8.32 | 10.41 | 8.32 | 8.64 | 4.25 | 6.16 / 4.39 | −6.5 / −1.2 | approach-queue following |
| 20 | 4.36 | 5.49 | 4.36 | 5.49 | – | – | +6.9 / +6.9 | 6 pairs, no VISSIM floor |
| 21 | 5.10 | **9.21** | 5.06 | **9.23** | 4.17 | 5.04 / 5.06 | +9.0 / +9.0 | newly exposed: downstream of 12→21 curve |
| 22 | 10.60 | 8.15 | 10.53 | 8.41 | 4.97 | 3.18 / 3.44 | +6.3 / +6.7 | improved; 7→22 curve speed left |
| 23 | 5.35 | 5.24 | 5.36 | 5.14 | 3.66 | 1.58 / 1.48 | +1.2 / +2.2 | unchanged |

**Links resolved purely by the length fix: 7, 9, 11, 14, 16, 18.** On each, the MAE fell by 2–8 mph with nothing else
changed (same binary, demand and junction types). The excess left is within the 0.7–2.7 mph band that the untouched free
links (2, 8, 13, 23) show from desired speed alone. Links 11 and 16 are at or below their VISSIM floor.
Link 5 dropped 9–11 mph from the fix and is close: its excess of 2.7 (FullModel) / 3.6 (secure) is at the top of that band.
Links 4, 10 and 22 improved by 1.3–2.6 mph but keep a curve-speed or desired-speed residual.

**Links that got worse once the network was true-scale: 12 (+9.5), 21 (+4.1), 6 (+3.7 secure / +1.9 FullModel), 19 (+2.1
secure).** The fix did not cause these errors; it exposed them. On the long net, vehicles reach the tight 12→21 connector at full
speed, and the node 1 approach queues form on 6 and 19 instead of on the stubs.

## 7. Where the residual error comes from

Pair-weighted split, so the parts add up to the headline exactly. Each link's excess over its VISSIM floor goes to one class, using the
same classes as calibration 4 (geometry/junction: 3, 4, 7, 12, 15, 16, 17, 19, 20, 21, 22; car-following/driver: 2, 5, 6,
8, 9, 10, 13, 14, 18, 23; route/demand beyond the floor: 11).

| Part | corr secure | corr FM | short secure | short FM | Δ from the length fix (secure / FM) |
|---|---:|---:|---:|---:|---|
| Route / demand: noise floor (stochastic arrivals, route draws) | 4.14 | 4.14 | 4.14 | 4.14 | 0 |
| Route / demand beyond the floor (link 11) | 0.00 | 0.00 | 0.39 | 0.39 | −0.39 / −0.39 |
| **Geometry / junction** | **1.56** | **1.56** | 1.63 | 1.69 | −0.07 / −0.13 |
| **Car-following / driver** | **1.19** | **1.00** | 2.06 | 1.70 | −0.87 / −0.70 |
| Total | **6.89** | **6.70** | 8.22 | 7.92 | −1.33 / −1.22 |

How to read it:
- **The length fix mostly removed error that had looked like car-following.** On the short net, links 5, 9, 14 and 18
  were slow because the 9–23 ft stubs queued, so their excess was a geometry artefact. The car-following class fell 0.87 mph (secure), and
  what is left is mostly a desired-speed offset: SUMO is 2–3.5 mph faster on every free link (16.11 m/s lanes, `speedFactor`
  1.0, against VISSIM's 32.7 mph mean desired speed). Of the 1.19 / 1.00 mph, links 6 and 19 contribute the difference between
  secure-gap and FullModel (the approach-queue following), and the rest is desired speed. That is a vType input, not the following law.
- **Geometry stays at about 1.6 mph, but its makeup changed.** Gains on 4, 7, 16 and 22 are cancelled by error newly exposed on 12 and
  21 (together 0.64 mph of the link-averaged mean). The cause is VISSIM's `radiusEffect="BRAKE"` on tight connectors (10023, radius 8.9 m:
  12.0 mph in VISSIM against 27.9 mph allowed on SUMO's `:10_0_0`), plus the node 1 merge queue sitting upstream on 16 and 17 in SUMO
  instead of on the merge connectors. Netconvert junction trimming (4: 0.83×, 15/16: 1.18×) is a minor part.
- **Route / demand is at its floor.** Link 11's excess dropped from 0.39 to 0.00, and the remaining 4.14 mph is the VISSIM-vs-VISSIM
  floor (STOCHASTIC inputs, random route draws, the 7 % HGV mix SUMO does not run). No SUMO setting can go under it with this metric.

## 8. Did the length fix move the error?

Yes, by 1.33 mph (secure) and 1.22 mph (FullModel), about 2.7–3× the seed sd. Travel time went from 0.29× to 0.92× of VISSIM. The excess
over the noise floor went from 4.08 / 3.78 to **2.75 / 2.56 mph**. This was already true in calibration 4: calibration 5 changes no
number. Collisions rose from 33/36 to 57/62 because vehicles now reach node 1 together at full speed. That is a node 1
`unregulated` junction issue, not a car-following one.

## Files

`%TEMP%\opencode\cal5w\`: `cal5.py`, `agg5.py`, `split5.py`, `cal5_{corr,ft}.json`, `agg_{corr,ft}.txt`,
`c5{corr,ft}.log` (`diff` against `cal4\c4{corr,ft}.log` and `cal4\agg_{corr,ft}.txt`: no differences), `frozen\`.
