# Dense-scenario validation: results

Date: 2026-12-02. I ran the scenario end to end. No Rust was edited and nothing was committed.

## Verdict: what was actually compared

| part | type |
|---|---|
| GEH / RMSE / queue / travel-time error against VISSIM on the dense network | **not done. No VISSIM reference exists for this network** (see §1) |
| Fundamental diagram, saturation point, demand-vs-served GEH, free-flow travel time, conservation, seed spread | **SUMO self-consistency only** (Rust `sumo.exe` against its own input demand and against the analytic free-flow values) |
| Reproducibility against `w74_dense_sweep.md` | SUMO against SUMO (same binary, same net): bit-identical |

No number below comes from VISSIM. None of it is a cross-simulator validation.

## 1. Why there is no VISSIM reference

- Every `.inpx` on this machine is either a Project1 copy (`D:\PROJECT1VISSIM\Project1.inpx` plus older and final copies
  under `D:\Kartikey Tilavat - Projects\...` and `D:\Projects\vs projects\...`) or a VISSIM `defaults*.inpx`. No `.inpx` of the dense
  network exists (searched `%TEMP%\opencode` and `D:\` to depth 5).
- The VISSIM reference runs (`vissim_reference_runs.md`) drive an existing `.inpx` over COM through
  `win32com` (pywin32). This task allows **Python stdlib only**, so COM is not available. Even with
  COM, the network, the connectors, the turn-only lane 0, the 4 vehicle inputs and the routing decisions would have to be
  built from scratch in VISSIM. That would be a new VISSIM model, not a reference for the same model.
- `tools/vissim/dense_validation.py` does not do a dense-network comparison either. It scales the
  **Project1** flows and compares them with the **unscaled** Project1 VISSIM export (`vissim_ref_60_nosig.csv`). For any
  scale ≠ 1 that comparison is between different demands, so I did not use it.

## 2. Setup

**Re-verified (2026-12-02, second pass):** I regenerated the net with the builder into a fresh directory. Apart from
header and comment lines it is identical to the stored `dense.net.xml`. Rerunning scale 0.4 / seed 2 with the same `sumo.exe` (built 07:24, before the
sweep) gives `st/ed/e2/ti.xml` that differ only in the timestamp, net path and wall-clock lines (inserted 950). The tables below are
current.

- Builder: `python tools/vissim/build_dense_scenario.py --out %TEMP%\opencode\dense_validation\net
  --netconvert sumo-rs-target\debug\netconvert.exe --ref-header`. `check_net` passed.
  netconvert gave the expected warnings that `AE_0`/`AW_0` have no incoming connection. The network is generated from plain
  XML in metres, so the `.inpx` feet/metres bug (`network_length_fix.md`) does not apply. Lane lengths
  are WA/AW 1492.8 m, EA/AE 492.8 m and AS/AN 186.4 m (the 2000 m geometry minus the junction). `dense.net.xml` is identical to
  `dense_sweep/net/dense.net.xml` except for the timestamp.
- **Geometry caveat:** only the eastbound weave (WA) is 1500 m long. The westbound approach EA is E(2000)→A(1500), so
  its weave is **500 m**. The builder's docstring ("1500 m weaving section") holds for one direction only.
- Binary: `sumo-rs-target\debug\sumo.exe`. The vType is the builder's (`Wiedemann`, `vissimW74=true`, ax 2 / bxAdd 2 / bxMult 3).
- Runs: demand scales 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 1.0, 1.25 × seeds 1, 2, 3, which is 30 runs, all of which exited 0.
  The flows run `end=900`, with `--step-length 0.1 --collision.action warn`. Routes come from the builder's own `routes_xml(scale, 900)`.
- Outputs: `edgeData` (60 s), one E2 detector over the full length of each WA/EA lane (60 s), tripinfo and statistics.
- Measures: per-lane density k = `laneDensity` and Edie flow q = k·v·3.6 per 60 s interval (the C++
  `MSMeanData_Net` definition). The steady window is t ∈ [300, 900) s. Queue is `maxJamLengthInMeters`
  (max over lanes and intervals) and the mean of `meanMaxJamLengthInMeters`. "Served" counts edge `left + arrived` in the
  steady window, in veh/h.
- Scripts and raw data are outside the repo: `%TEMP%\opencode\dense_validation\{run_fd.py,analyze.py,results.json,runs\}`.

## 3. Fundamental diagram (mean of 3 seeds, steady window)

| scale | demand veh/h | entry veh/h/lane | inserted veh/h (±sd) | backlog @900 s | WA k veh/km/lane | WA q veh/h/lane | WA v km/h | EA k | EA q | EA v | WA queue max / mean m | EA queue max / mean m |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 0.10 | 960 | 160 | 960 ± 0 | 0 | 3.3 | 160 | 48.4 | 3.2 | 158 | 49.0 | 5 / 0 | 5 / 0 |
| 0.20 | 1920 | 320 | 1920 ± 0 | 0 | 6.8 | 318 | 47.0 | 9.6 | 314 | 37.9 | 22 / 0 | 117 / 12 |
| 0.30 | 2880 | 480 | 2880 ± 0 | 0 | 11.3 | 478 | 42.4 | 14.0 | 467 | 34.0 | 24 / 0 | 39 / 0 |
| 0.40 | 3840 | 640 | 3737 ± 55 | 26 | 22.3 | 615 | 28.0 | 39.4 | 559 | 14.4 | 431 / 63 | 380 / 83 |
| 0.50 | 4800 | 800 | 3965 ± 159 | 209 | 47.7 | 541 | 12.7 | 42.6 | 513 | 12.1 | 1398 / 386 | 397 / 104 |
| 0.60 | 5760 | 960 | 4223 ± 43 | 384 | 50.7 | 606 | 12.4 | 42.0 | 537 | 12.8 | 1393 / 294 | 394 / 107 |
| 0.70 | 6720 | 1120 | 3735 ± 55 | 746 | 58.6 | 448 | 8.4 | 47.2 | 473 | 10.5 | 1448 / 637 | 432 / 131 |
| 0.80 | 7680 | 1280 | 3923 ± 318 | 939 | 48.7 | 596 | 12.9 | 49.7 | 444 | 10.0 | 1385 / 318 | 435 / 168 |
| 1.00 | 9600 | 1600 | 4141 ± 29 | 1365 | 48.7 | 595 | 12.9 | 43.2 | 517 | 12.0 | 1401 / 299 | 398 / 108 |
| 1.25 | 12000 | 2000 | 4168 ± 43 | 1958 | 46.3 | 624 | 14.5 | 43.0 | 507 | 11.8 | 1242 / 252 | 389 / 108 |

The "inserted" rate is taken over the whole 900 s.

**Binned FD, WA (eastbound, 1500 m weave). All 60 s intervals, t ≥ 300, all scales and seeds:**

| k veh/km/lane | 0-5 | 5-10 | 10-15 | 15-20 | 20-25 | 25-30 | 30-35 | 35-40 | 40-45 | 45-50 | 50-55 | 55-60 | 60-65 | 65-70 | 70-75 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| n | 30 | 30 | 30 | 8 | 15 | 8 | 13 | 22 | 17 | 22 | 40 | 47 | 5 | 6 | 6 |
| q mean veh/h/lane | 160 | 318 | 478 | 624 | 618 | 613 | **735** | 702 | 660 | 598 | 563 | 518 | 407 | 316 | 211 |
| q max | 171 | 339 | 510 | 644 | 673 | 713 | **787** | 770 | 748 | 663 | 645 | 627 | 479 | 359 | 260 |

EA (westbound, 500 m weave) has a similar shape. Its peak mean q is 590 veh/h/lane at k 35–40 (max 735), and most
congested intervals sit at k 40–45 (n = 145, q 525).

**Reading of the FD:**
- **Free-flow branch:** q/k ≈ 48 km/h at k < 10, against the 50 km/h limit. Flow tracks demand exactly up to scale 0.3.
- **Capacity / saturation:** the link FD peaks at about **735 veh/h/lane (max 787) at k ≈ 30–35 veh/km/lane**, at about 22 km/h.
  The system saturates between **scale 0.3 and 0.4**, which is 480–640 veh/h/lane at entry and 2880–3840 veh/h in total.
  Above that, the total insertion rate plateaus at **≈ 3700–4200 veh/h**. That is about 1550–1650 veh/h served per direction, and the excess is held
  in the insertion backlog (1365 vehicles at scale 1.0). The builder's assumption that scale 1.0 is "about capacity" (1800 veh/h/lane) is
  wrong by a factor of about 2.5. Capacity is set by the weave and the turn-lane bottleneck at A, not by the through lanes.
- **Congested branch:** q falls to about 210 veh/h/lane at k 70–75. Extrapolated, the jam density is about 80 veh/km/lane, which is about 12.5 m
  spacing. The WA queue reaches the full 1500 m approach from scale 0.5 (max jam 1398 m). EA is capped at its 493 m length.
- Above scale 0.5 every congested measure plateaus: k ≈ 47–50, q ≈ 600 and v ≈ 13 km/h on WA. Extra demand only grows the backlog
  outside the network, so the plateau does not mean the model is insensitive to demand.
- This is a **link-averaged** FD of a weaving section (60 s × 1.5 km cells that mix queued and moving traffic), not a
  homogeneous-road point FD. Read the low capacity value with that in mind.

## 4. Self-consistency checks

**Served vs demanded flow, GEH per link (veh/h, steady window, seed mean). This compares SUMO with its own input, not with VISSIM:**

| scale | WA | EA | AE | AS | AW | AN | links GEH<5 |
|---:|---|---|---|---|---|---|---:|
| 0.10 | 484/480 (0.2) | 480/480 (0.0) | 370/360 (0.5) | 118/120 (0.2) | 360/360 (0.0) | 120/120 (0.0) | 100% |
| 0.20 | 970/960 (0.3) | 922/960 (1.2) | 714/720 (0.2) | 240/240 (0.0) | 716/720 (0.1) | 224/240 (1.1) | 100% |
| 0.30 | 1448/1440 (0.2) | 1380/1440 (1.6) | 1086/1080 (0.2) | 372/360 (0.6) | 1062/1080 (0.6) | 340/360 (1.1) | 100% |
| 0.40 | 1656/1920 (6.2) | 1680/1920 (5.7) | 1268/1440 (4.7) | 426/480 (2.5) | 1268/1440 (4.7) | 408/480 (3.4) | 67% |
| 0.50 | 1390/2400 (23.2) | 1552/2400 (19.1) | 1008/1800 (21.1) | 356/600 (11.2) | 1154/1800 (16.8) | 388/600 (9.5) | 0% |
| 0.60 | 1656/2880 (25.7) | 1624/2880 (26.5) | 1220/2160 (22.9) | 448/720 (11.3) | 1194/2160 (23.6) | 420/720 (12.6) | 0% |
| 0.70 | 1212/3360 (44.9) | 1480/3360 (38.2) | 882/2520 (39.7) | 286/840 (23.3) | 1006/2520 (36.1) | 384/840 (18.4) | 0% |
| 0.80 | 1576/3840 (43.5) | 1400/3840 (47.7) | 1184/2880 (37.6) | 408/960 (21.1) | 970/2880 (43.5) | 372/960 (22.8) | 0% |
| 1.00 | 1572/4800 (57.2) | 1548/4800 (57.7) | 1180/3600 (49.5) | 396/1200 (28.5) | 1158/3600 (50.1) | 370/1200 (29.6) | 0% |
| 1.25 | 1638/6000 (70.6) | 1524/6000 (73.0) | 1228/4500 (61.1) | 416/1500 (35.0) | 1114/4500 (63.9) | 380/1500 (36.5) | 0% |

Below saturation (≤ 0.3) the model conserves and serves its demand (all GEH < 2), with the 3:1 through/turn
split preserved. Above saturation the high GEH reflects the demand the network cannot serve, not a model error.

**Travel time (arrived trips departing at ≥ 300 s; free flow (1492.8 + 492.8)/13.89 = 143.0 s), plus safety:**

| scale | east_through tt s | west_through tt s | depart delay E / W s | collisions (sum, 3 seeds) | ebrake (mean) | teleports (sum) |
|---:|---:|---:|---:|---:|---:|---:|
| 0.10 | 147 (+3%) | 144 (+1%) | 0.0 / 0.0 | 0 | 0 | 0 |
| 0.20 | 150 (+5%) | 153 (+7%) | 0.0 / 0.0 | 0 | 0 | 1 |
| 0.30 | 162 (+14%) | 162 (+14%) | 0.0 / 0.0 | 0 | 0 | 0 |
| 0.40 | 212 (+49%) | 213 (+49%) | 0.0 / 4.7 | 0 | 154 | 0 |
| 0.50 | 356 (+149%) | 215 (+50%) | 0.0 / 89.7 | 0 | 248 | 1 |
| 0.60 | 334 (+134%) | 207 (+45%) | 0.5 / 162.3 | 0 | 437 | 0 |
| 0.70 | 449 (+214%) | 224 (+57%) | 50.6 / 252.9 | 0 | 650 | 3 |
| 0.80 | 328 (+129%) | 248 (+74%) | 119.4 / 299.9 | 0 | 823 | 2 |
| 1.00 | 337 (+135%) | 206 (+44%) | 179.4 / 294.3 | 0 | 912 | 0 |
| 1.25 | 299 (+109%) | 218 (+53%) | 231.4 / 334.1 | 0 | 927 | 0 |

- Free-flow travel time comes within 1–3% of the analytic value at scale 0.1.
- Above saturation, in-network travel time stops rising: the queue is capped by the link length, and the delay moves into
  `departDelay`. Westbound, the 500 m approach fills first, so its depart delay is higher and its in-network delay lower.
  Tripinfo covers only arrived trips. That biases high-scale travel times low and makes them non-monotonic. Scale 0.7 is
  also one deep-jam regime: the WA mean queue is 637 m on all 3 seeds.
- Teleports: 8 in total over 30 runs, 7 `wrongLane` (a mandatory lane change that never succeeded) and 1 `jam`. There are 0 collisions and no
  emergency stops. Emergency braking grows with demand, from 0 up to about 930 per run.
- Seed spread: insertion sd ≤ 55 veh/h, except 159 at scale 0.5 and 318 at 0.8. Near and above capacity the
  outcome depends on the seed (queue onset), so 3 seeds give only a rough estimate there.
- Reproducibility: at scale 1.0, seeds 1–3 give inserted 1039/1027/1040 and ebrake 933/911/891. That is identical to the
  `w74_dense_sweep.md` default rows from `oat.json`, so the run is deterministic.

## 5. What would make this a real validation

Build the same network in VISSIM: 2 × 3-lane links (1500 m and 500 m) plus 1-lane side links, lane 0 turn-only via
connectors, the 4 vehicle inputs and static routes with the same volumes, W74 with ax 2 / bxAdd 2 / bxMult 3. Run it over COM (pywin32,
outside the stdlib-only constraint) with the trajectory export of `vissim_reference_runs.md`. Then compare
per-link GEH on served flow, RMSE of the 60 s speed, max queue on WA/EA and travel-time error at, for example, scales 0.3 / 0.5 / 1.0.
The scale-0.3 to 0.4 saturation and the ~735 veh/h/lane link capacity above are the quantities to check against VISSIM.
