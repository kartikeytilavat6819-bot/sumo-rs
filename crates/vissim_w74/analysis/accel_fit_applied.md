# accel/decel fit applied (item 530): REJECTED, build_scenario.py reverted

BEST line of `accel_decel_fit.py`: `accel=2.0 decel=2.5 bins_ok=2/8; pooled link MAE 5.75 mph vs cal6 baseline 5.49 (+0.26)`.
Applied as `accel="2.0" decel="2.5" emergencyDecel="9.0"` (SUMO default 9, >= decel) on the three car vTypes.

| metric | before (cal6) | after (2.0 / 2.5 / 9.0) | limit |
|---|---|---|---|
| bins within 25 % (accel_profile_oracle, accel p95, of 5) | 3/5 | 3/5 (15-20 and >20 fail, S/V p95 7.46 -> 6.78) | >= 4/5 |
| TTC p5 ratio SUMO/VISSIM (p5 15.52 s VISSIM) | 0.51 (7.92 s) | 0.50 (7.74 s) | - |
| collision warnings, seeds 1-10 | 0 | 0 | 0 |
| pooled link MAE, seeds 1-10 x VISSIM nosig 1-3, 30.1-330 s | 5.49 | 5.75 | <= 5.60 |
| stop approach (sig replay): p50 brake distance S/V, p50 decel S/V | 1.73, 0.11 | 2.23, 0.11 | 0.75-1.25 |

Blocked by: bins within 25 % stayed 3/5 (needs 4/5) and pooled MAE 5.75 > 5.60. Collisions were fine (0).
Free-flow decel p5 at 5-20 m/s now matches (-2.5 vs VISSIM -2.5..-2.75), but a>0 at 0-5 m/s stays 0.30 vs 1.26
(Wiedemann following, not the vType accel, limits it) and the stop-approach brake distance got worse (63 -> 81 m).
Reverted: `git checkout tools/vissim/build_scenario.py`. Frozen inputs patched only temporarily and restored.

## Repro
```
python tools/vissim/accel_decel_fit.py                       # BEST line
# patch car vTypes (accel_decel_fit.patch_vtypes) in cal6w/frozen + p1demand/frozen after.rou.xml and the
# replay_s*_stop.rou.xml vissimCar type, then:
python tools/vissim/accel_profile_oracle.py
python tools/vissim/ttc_distribution.py
python tools/vissim/stop_approach_profile.py --rerun
# pooled MAE + collision count: the cal6_attribution.py "base" run (seeds 1-10 x VISSIM 1-3), counting
# "collision" in sumo's output (--collision.action warn)
```
Caveat: the three oracle scripts read the frozen `after.rou.xml`, not build_scenario.py output, so I patched those
inputs with the same values for the "after" runs (driver was a scratch script in /tmp, not committed).
