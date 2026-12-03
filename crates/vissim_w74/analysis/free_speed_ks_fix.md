# Free-speed KS fix attempt (worst type D 0.461): BLOCKED, nothing applied

No file under `tools/vissim/` changed (scratch scripts only, `%TEMP%/s`, `fsk_exp`). MAE stays 5.49 and collisions 0 because no change was kept.

## 1. VISSIM free-flow speeds (nosig seeds 1-3, links 13+19, no leader within 8 s headway, speed > 0.5, t 30.1-330)
| type | n | mean | sd | p5 | p50 | p95 | VISSIM des_speed mean/sd |
|---|---|---|---|---|---|---|---|
| 100 | 4974 | 31.68 | 3.05 | 25.4 | 32.0 | 35.5 | 32.60 / 1.77 |
| 190 | 191 | 33.04 | 2.34 | 27.8 | 33.0 | 36.5 | 33.64 / 1.64 |
| 200 | 122 | 27.61 | 4.72 | 18.2 | 29.0 | 32.1 | 32.09 / 2.02 |

## 2. The .inpx source already gives what SUMO uses
`Project1.inpx` composition 1 maps types 100/190/200 all to desired-speed distribution 50 (uniform 48-58 km/h: mean 53.0, sd 2.89 km/h = 32.9 mph, 1.8 mph sd). `build_scenario.speed_factor` already emits `normc(0.9138,0.0498,0.8276,1.0000)` for all three (frozen after.rou.xml identical). Deriving from the inpx therefore changes nothing. The gap is not in the desired-speed input: type 200 has the same distribution as type 100 but a VISSIM free-flow mean 4.5 mph lower (25.0 in the scoreboard sample), i.e. heavy-vehicle behaviour (max accel/decel functions, not mapped, see `shortcut:` in build_scenario.vehicle_types).

## 3. Per type, scoreboard sample (`free_speed_ks.py`: 60 m leader gap, 3 seeds)
| type | VISSIM mean/sd/p5/p50/p95 | SUMO before | D before |
|---|---|---|---|
| 100 | 29.96 / 5.62 / 19.2 / 31.4 / 35.6 | 31.51 / 5.68 / 18.8 / 33.1 / 35.3 | 0.299 |
| 190 | 29.48 / 5.72 / 18.7 / 30.8 / 35.5 | 30.22 / 6.06 / 17.0 / 32.5 / 35.0 | 0.273 |
| 200 | 24.98 / 5.70 / 15.9 / 25.2 / 32.8 | 29.95 / 5.43 / 17.2 / 32.1 / 35.1 | 0.461 |

"After" = unchanged (inpx-derived factors equal the current ones). Diagnostic only, NOT applied (it is fitting, which the task forbids): speedFactor set from the VISSIM free-flow means.
| variant | D 100 / 190 / 200 | SUMO mean type 200 |
|---|---|---|
| type 200 only: mean 25.0, sd 5.0 mph | 0.287 / 0.276 / 0.357 | 28.74 |
| all types fitted (31.5/5.6, 30.2/5.7, 25.0/5.7) | 0.242 / 0.273 / 0.406 | 29.20 |

Even with a fitted factor the type-200 SUMO mean only drops to ~29 (needs 25) and worst D stays 0.36-0.41; types 100/190 stay 0.24-0.29. The VISSIM samples are dominated by slowdowns (p5 16-19 mph) that SUMO free flow lacks, so a speedFactor shift cannot close it.

## Verdict
Success criterion (worst D < 0.2) not met; blocker is type 200 (D 0.461): same desired-speed distribution as the cars, but VISSIM trucks run ~5 mph slower. Fix needs the unmapped heavy-vehicle acceleration/deceleration functions (and a per-speed-cap), not speedFactor. Pooled link MAE 5.49 (<= 5.60), collisions 0: unchanged.
