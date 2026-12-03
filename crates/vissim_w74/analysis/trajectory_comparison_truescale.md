# Project1 per-vehicle trajectory comparison on the true-scale net (Poisson demand, secure-gap and FullModel)

Date: 2026-12-02. This is measurement only: no Rust edits, no commits. It re-runs `trajectory_comparison.md` (old: 0.3048×-short
net, regular `vehsPerHour` arrivals, one vType) on the frozen adopted-demand inputs from `project1_demand.md`.

## Setup

- **Inputs:** `%TEMP%\opencode\p1demand\frozen\{sumo.exe, net.xml, after.rou.xml}`, with flows set to `end="330"` (as `p1demand\run.py` does).
  The true-scale net's link lengths match VISSIM within ±5 % on 18 of 22 links (exceptions: 4 at 0.84, 15/16 at 1.19, 19 at 1.07).
- **Models:** `sg` = `after.rou.xml` unchanged (`vissimW74=true`). `fm` = the same file plus `vissimW74FullModel=true` on all 5 vTypes.
- **Runs:** `-b 0 -e 330 --step-length 0.1 --seed {1,2,3} --collision.action warn`, `--fcd-output`. Collision warnings sg 10/5/7, fm 6/5/7;
  emergency brakes sg 16/11/9, fm 14/14/11.
- **Method:** `traj_cmp\compare.py` copied to `%TEMP%\opencode\traj2\compare.py`. The changes are only paths (HERE, NET, FCD file tag) plus one
  appended block that prints the mid-link headways per link (the existing `crossings()`/`headways()`, lanes pooled). `compare_old.py` is the
  same script on the old FCDs. Because `project1_sumo/Project1.net.xml` has since been re-imported at true scale, it takes the old lane lengths
  from the old `out_tol5.txt`. It reproduces the old `out_tol5.txt` exactly (diff is empty apart from line endings).
- **Outputs:** `out_{sg,fm}_tol{2,5,10}.txt`, `out_old_tol5.txt`, `perlink_{sg,fm}.txt` (`perlink.py`), and `mc.py` (the chance-level check).

## Results (5 s tolerance, pooled over seeds 1–3)

| | old (short net, regular) | **secure-gap** | **FullModel** | VISSIM |
|---|---:|---:|---:|---:|
| matching rate, % of VISSIM (n pairs) | 63.5 (224) | **51.3 (181)** | **51.3 (181)** | – |
| chance level for these arrival processes (`mc.py`, 2000 draws) | 63.8 ± 4.0 (Poisson–regular) | 49.1 ± 5.3 (Poisson–Poisson) | same | – |
| matching rate at 2 s / 10 s tolerance | 33.4 / 73.9 | 32.6 / 64.9 | 32.9 / 64.9 | – |
| position RMSE [ft], mean (median) | 118.5 (67.8) | **102.3** (77.8) | **101.0** (81.6) | – |
| speed RMSE [mph], mean (median) | 12.9 (11.2) | **8.44** (7.39) | **8.42** (7.73) | – |
| same-exit pairs: position / speed RMSE | 93.4 / 11.6 (n=121) | 84.4 / 6.78 (n=103) | 82.9 / 6.79 (n=103) | – |
| mean speed bias VISSIM − SUMO [mph] | +8.0 | −1.0 | −1.4 | – |
| time to end, SUMO − VISSIM [s] | −23.0 | −1.9 | −2.5 | – |
| population travel time [s] (n) | 11.7 (342) | 31.2 (346) | 30.4 (346) | 34.8 (353) |
| vehicle-seconds in network, s1/s2/s3 | 1386/1381/1625 | 4034/4706/3611 | 3900/4607/3596 | 4676/4616/4463 |
| headway link 2: n, median / p10 / p90 [s] | 63, 10.56 / 9.79 / 20.57 | 92, 7.41 / 2.33 / 20.43 | 92, 7.49 / 1.98 / 19.12 | 73, 7.67 / 2.05 / 29.81 |
| headway link 10 | n=0 (see note) | 85, 6.39 / 1.76 / 24.48 | 85, 6.39 / 1.69 / 24.48 | 104, 5.52 / 1.48 / 19.22 |
| headway link 13 | 87, 10.26 / 10.07 / 10.43 | 93, 8.04 / 1.84 / 19.33 | 93, 7.87 / 1.77 / 19.33 | 83, 7.66 / 1.58 / 25.14 |
| all common link-lanes: p10 / p90 [s] | 4.14 / 16.89 | 2.17 / 21.32 | 2.06 / 21.30 | 1.69 / 21.08 |

The headways are time headways at each lane's mid-point, with lanes pooled per link. Note on old link 10: the short net's 29.9 ft stub was
entered beyond its 15 ft midpoint (insertion at `departPos=base`, about 14.7 ft), so there were no crossings.

Reading:

- **The matching rate fell, and that is expected; it is not a model regression.** It measures the chance that two independent arrival
  streams coincide within 5 s. Both values sit at the chance level of their arrival processes: old 63.5 vs 63.8, new 51.3 vs 49.1.
  The rate cannot rise by improving the car-following model, so it should no longer serve as a quality metric. Use the per-pair RMSE instead.
- **The per-pair error improved.** Speed RMSE fell 12.9 → 8.4 mph (same-exit pairs 11.6 → 6.8). The time-to-end gap shrank from −23 s to −2 s,
  and travel time and vehicle-seconds are now within 10–15 % of VISSIM. Position RMSE fell less (118 → 101 ft), because the mean now carries
  the per-pair spread of random routes and queue positions instead of one systematic offset (the median rose from 68 to 78–82 ft).
- **The headways now have VISSIM's short end.** p10 is 1.7–2.3 s against VISSIM's 1.5–2.1 s, where the old regular stream gave 9.8–10.1 s.
  Medians are within 0.9 s. SUMO's p90 is lower on links 2 and 13 (19–20 vs 25–30 s), but those tails are about 10 samples per link.
  Link 10 receives fewer vehicles than VISSIM (85 vs 104 headways): VISSIM input 10 runs at 36.3 veh per 300 s against the 28 configured
  (`project1_demand.md`).
- **secure-gap vs FullModel:** the pooled metrics agree within 1.3 %. FullModel differs locally: on link 6, the per-pair speed difference is
  +3.8 → +0.8 mph and time +3.6 → +0.3 s (`perlink_*.txt`); on link 17 it gets faster than VISSIM (29.1 vs 23.1 mph; secure-gap 20.4).

## Largest remaining per-vehicle difference: speed on link 12 and connector 10023 (VISSIM curve braking not imported)

Per matched same-exit pair, mean speed on each link, VISSIM − SUMO (`perlink.py`):

| link | n | secure-gap Δv [mph] | FullModel Δv [mph] |
|---|---:|---:|---:|
| **12** | 41 | **−12.5** | **−12.5** |
| 21 (after 12) | 41 | −6.5 | −6.4 |
| 22 | 14 | −3.9 | −3.8 |
| 2 | 30 | +4.2 | +3.8 |
| all other links with n ≥ 14 | | within ±3.8 | within ±4.4 |
| (19, n=3) | 3 | +10.9 | +5.0 |

Evidence:

1. VISSIM slows steadily along link 12, from 25.2 mph (0–20 ft) to 12.1 mph (100–120 ft), and never stops (stop share 0). Desired speed
   there is 32.8 mph. SUMO holds 30.9 mph on link 12 in both models.
2. All 44 VISSIM vehicles in seed 1 that leave link 12 take connector 10023 (12 → 21). On it VISSIM averages 12.0 mph (min 4.0, p90 16.1,
   n=2981 rows). SUMO's equivalent internal lane `:10_0_0` averages 25.3 mph (min 23.1), with a lane speed of 12.46 m/s (27.9 mph).
3. In `Project1.inpx`, connector 10023's polyline has radii of 8.86–12.1 m, all with `radiusEffect="BRAKE"`. Car curve-speed function 1
   (`curvSpeedFunc no="1"`, x = radius in m, y = km/h) gives 8.6 km/h at 5 m and 16.4 km/h at 10 m, which interpolates to about 9 mph at 8.86 m.
   That matches VISSIM's slowdown. The `.inpx` holds 218 `BRAKE` polyline points.
4. Nothing under `crates/sumo_core/src/netimport` mentions `radiusEffect` or `curvSpeed`, so the import drops VISSIM's curve-speed
   reduction. SUMO's only curve limit is netconvert's internal-lane speed, which is about 3× higher here.

The difference is the same in both models, so it does not come from car following. It also carries over to link 21 (−6.5 mph) as VISSIM
vehicles accelerate out of the curve. In time per vehicle, the largest item is link 11, where VISSIM is +3.2 s slower (queue; stop
share 0.19 vs 0.15). VISSIM connectors versus SUMO internal lanes give +1.1 s (secure-gap) and +0.2 s (FullModel) per vehicle.

## Not done

- Importing VISSIM curve speeds, which would also affect other connectors with small radii; I did not map those connector by connector.
- Signals-on runs, lane-level breakdowns, and more than 3 seeds.
