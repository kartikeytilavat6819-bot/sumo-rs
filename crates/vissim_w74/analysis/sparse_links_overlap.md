# Sparse-link overlap behind the Project1 link MAE

Repro: `python tools/vissim/sparse_links_overlap.py` (self-check: `--self-test`). VISSIM nosig seeds 1-3 vs SUMO Poisson seeds 1-10, cal6 net, window 30.1-330 s. Pairs max 30 = 3 VISSIM x 10 SUMO seeds.

## Per link (veh = mean vehicles per seed, smp = 0.1 s samples summed over seeds, bins = overlapping time bins)

```
link  VIS veh SUMO veh   VIS smp  SUMO smp  pairs    bins     MAE
   2     25.3     28.1       365       402     30    1585    3.05
   3      4.0      1.5        91        32      4      67    9.71
   4     42.0     46.6      2248      2432     30   31095    7.25
   5     33.3     39.6      1985      2388     30   25048    2.97
   6     34.0     32.8      1655      2657     30   20067    7.28
   7     26.3     24.7      3500      2793     30   41605    3.32
   8     34.3     29.0       680       601     30    3610    3.48
   9     35.0     29.0       697       626     30    3810    2.47
  10     36.3     29.2       811       532     30    3715    2.65
  11     38.3     37.4      5376      4273     30   60553    4.56
  12     43.0     45.2      1866      2498     30   30041    7.57
  13     29.7     30.2      2021      2042     30   23896    2.17
  14     25.0     22.7      2176      1987     30   22702    2.74
  15      5.7      6.5       107       207     15     289    9.31
  16     28.3     26.1      1274      1614     30   11082    9.83
  17     29.7     34.6      1003      1291     30    9856    8.53
  18     22.7     18.1       397       323     30    1341    3.20
  19     11.3     10.6       229       596     28    1082   13.89
  20      3.7      4.4       105       138      5      84    7.09
  21     42.7     44.0      1304      1812     30   22681    7.65
  22     27.0     24.0      2352      1946     30   24991    4.90
  23     33.7     32.6      1927      2042     30   23010    4.70
```

## Links with < 10 pairs

Only links 3 (4 pairs) and 20 (5 pairs). Links 15 (15 pairs) and 22 (30) are NOT empty in this run; the "no overlap" statement in STATUS.md section 3 is stale. Link 19 has 28 pairs.

- link 3: 4 pairs, 67 bins -> TIME (SUMO t 30.1/233.7/324.3, VISSIM t 35.0/136.8/329.2 = first/median/last s)
- link 20: 5 pairs, 84 bins -> TIME (SUMO t 38.3/164.9/329.5, VISSIM t 60.2/211.5/323.3 = first/median/last s)
- COUNT MISMATCH link 3 (VISSIM 4.0, SUMO 1.5 vehicles)

Cause for both is TIME, not DEMAND/EDGE-ID: both simulators have vehicles on the link, so no .inpx routing decision or SUMO edge id is responsible. They simply have very few vehicles (VISSIM 4.0 / 3.7 per seed) at different times. Link 3 also has fewer SUMO vehicles (1.5 vs 4.0), a small-sample shortfall, not a missing route.

## Pooled link MAE

- Headline, all 22 links, pair-weighted: 5.49 mph (script: 5.50).
- Links with >= 10 pairs only (20 links, excluding 3 and 20), pair-weighted: **5.45 mph**; unweighted mean of link MAEs 5.58 (all links unweighted: 5.83).
- Excluding them barely moves the pooled value: they hold 9 of the 641 pairs.
