# Project1 structural fix: routes stopped at the VISSIM destination link

Date: 2026-12-02. Follows `project1_calibration3.md` and STATUS.md §3 ("links 2, 3, 12, 21 and 22 never overlap").
Only `tools/vissim/build_scenario.py` and `tools/vissim/compare_scenario.py` changed. No Rust changed.

## Evidence

**All five links exist in `Project1.net.xml`** (`grep '<edge id="N"'`):

| Link | SUMO edge | lane length | VISSIM link length |
|---:|---|---:|---:|
| 2  | `2` from 0 to 1        | 2.64 m  | 21.6 ft ≈ 6.6 m |
| 3  | `3` from 0 to 1        | 2.71 m  | 23.0 ft ≈ 7.0 m |
| 12 | `12` from 2 to 10      | 10.77 m | |
| 21 | `21` from 10 to 21-end | 10.34 m | |
| 22 | `22` from 6 to 22-end  | 30.22 m | |

**Routes that use each link, before the fix** (`grep -cE 'edges="([^"]* )?N( [^"]*)?"'`, the same result in
`Project1.rou.xml`, `Project1_cal2_best`, `_full`, `_fullmodel`, `_normal` and `cal3/run.rou.xml`):
link 2 → 2 routes, link 3 → 1, **links 12, 21, 22 → 0**.

**The cause.** The `.inpx` has 4 vehicle inputs (13, 10, 23, 5) and 4 static routing decisions with 3 routes each.
Each VISSIM route ends at its `destLink` (4, 7, 11 or 14), and `build_scenario.py` ended the SUMO route there too.
In VISSIM a vehicle keeps driving after its route ends. The connectors after the destination links lead on
without a choice:

```
conn 10007 from 4  to 12
conn 10023 from 12 to 21      (21: no outgoing connector, so the network ends)
conn 10024 from 7  to 22      (22: no outgoing connector, so the network ends)
```

SUMO already has these connections (`4→12 via :2_0_0`, `12→21 via :10_0_0`, `7→22 via :6_0_0`). SUMO vehicles
left the network at the end of 4 or 7, and VISSIM vehicles drove on to 12/21 or 22. That is why 12/21/22
never overlapped.

**Links 2 and 3 are a different problem.** Routes already use them, and SUMO samples vehicles on `2_0` in
every seed (12–16 rows) and on `3_0` in seed 4 (20 rows). netconvert trimmed both edges to about 2.7 m, so a
vehicle stays on them for only 1–2 steps. VISSIM has 44 rows on link 2 and 21 rows on link 3 (t 41.6–43.6 s only).
The two never land in the same 0.1 s step. The route generator cannot fix this: it needs a different net import
(less junction trimming) or a metric that also counts the internal lanes `:0_*`/`:1_*`.

**A side finding about the oracle CSV.** In `vissim_ref_60_nosig.csv`, `No` runs 1..n in every one of the 546 steps,
so it is the row index from `GetMultiAttValues`, not the vehicle number. The "17 vehicles" figure in the
calibration reports is therefore wrong. The `Link`/`Speed` columns are row-consistent, so the per-link metric still holds.

## Fix

`build_scenario.py` now reads the connectors' `fromLinkEndPt`/`toLinkEndPt` from the `.inpx`. After the
`destLink`, it extends each route along the single outgoing connector until it reaches the end of the network.
(`shortcut:` the extension stops where a link has more than one successor. Project1 has no such link after a destination.)
The generated routes:

```
r_13_2  13 2 4 12 21       r_13_3  13 3 7 22        r_10_1  10 9 8 18 7 22
r_23_3  23 6 15 4 12 21    r_5_1   5 17 4 12 21     r_5_2   5 17 7 22
(r_13_1, r_10_2, r_10_3, r_23_1, r_23_2, r_5_3 end at 11/14, which are sinks, and are unchanged)
```

`compare_scenario.py` now also prints the calibration-3 metric. For each link it counts the overlap steps
(0.1 s steps where both sims have a vehicle on it, SUMO internal lanes skipped) and the MAE of the link-mean speed.

## Numbers

Setup as in calibration 3: `cal3/sumo.exe`, secure-gap default vType, `flow` demand, step 0.1 s, seeds 1–10,
`--collision.action warn`. Driver: `opencode/structfix/run.py`, log in `run.log`. The "before" run uses the backed-up
`Project1_pre_structural.rou.xml` and reproduces calibration 3 exactly (9.50 ± 1.17).

| | before | after |
|---|---:|---:|
| overlapping links per seed (of 20) | 11–15 (mean 13.0) | 13–18 (mean 15.8) |
| links with overlap in some seed | 15 | **18** (+12, 21, 22) |
| mean link MAE (mph, over the overlapping links) | 9.50 ± 1.17 | **8.73 ± 1.10** |
| collisions | 0 | 0 |

Per-link MAE (mph, mean over the seeds that overlap, count in brackets):

| Link | before | after | | Link | before | after |
|---:|---:|---:|---|---:|---:|---:|
| 2  | – (0)      | – (0)      | | 13 | 4.99 (10)  | 3.98 (10) |
| 3  | – (0)      | – (0)      | | 14 | 4.10 (9)   | 4.20 (9)  |
| 4  | 10.04 (10) | **8.19** (10) | | 15 | 32.09 (2) | 32.09 (2) |
| 5  | 6.87 (10)  | 6.87 (10)  | | 16 | 21.63 (6)  | 21.63 (6) |
| 6  | 12.10 (10) | 12.10 (10) | | 17 | 10.29 (10) | 10.30 (10) |
| 7  | 19.64 (10) | 19.65 (10) | | 18 | 4.89 (6)   | 4.89 (6)  |
| 8  | 7.09 (10)  | 7.09 (10)  | | 21 | – (0)      | **3.65** (10) |
| 9  | 7.22 (10)  | 7.22 (10)  | | 22 | – (0)      | **8.77** (8)  |
| 10 | 9.48 (10)  | 9.48 (10)  | | 23 | 5.99 (10)  | 5.95 (10) |
| 11 | 5.63 (7)   | 5.70 (7)   | | 12 | – (0)      | **6.26** (10) |

Part of the mean-MAE drop comes from the new links, which are easier (3.65–8.77 mph). On the links that overlapped before,
link 4 improved by 1.85 mph and link 13 by 1.0 mph. The likely reason, not traced, is that vehicles no longer reach the end of
their route on link 4. Everything else is unchanged.

## Still open

- **Link 7 (19.65 mph MAE)** did not change. Its routes now continue to 22, but SUMO still drives at about 30 mph where
  VISSIM yields at 10.7 mph. That needs conflict-area/priority behaviour at node 1, which netconvert maps to `m` (minor)
  links. It is not a routing problem.
- **Links 15/16 (32/22 mph, 2 and 6 seeds)** did not change. Queueing, too few overlaps.
- **Links 2/3** have routes but no overlap (see above). They need a net-import or metric change, not a generator change.
