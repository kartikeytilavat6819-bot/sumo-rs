# Scoreboard row 6 "lane changes per 300 s": why it is 0.0 vs 0.0, and a corrected count

Date: 2026-12-02. Measurement only; scratch scripts `%TEMP%\lcraw.py`, `lcwide.py`, `lcpois.py` (not committed).

## 1. Cause: the data really has no lane changes (not a counting bug)

Raw check of `vissim_ref/nosig_seed{1,2,3}_traj.csv` (and `sigon_seed{1,2,3}`), no exclusions applied except bus type 300:

| seed | rows | vehicles | max lane index | multilane links | same-link LC | link-change with lane-index change |
|---|---:|---:|---:|---|---:|---:|
| 1 | 46758 | 142 | 1 | none | 0 | 0 |
| 2 | 46160 | 144 | 1 | none | 0 | 0 |
| 3 | 44629 | 139 | 1 | none | 0 | 0 |

Every sample has lane `<link>-1` (sigon: max lane 1 too). The frozen SUMO net (`p1demand/frozen/net.xml`) has 23 edges, all 1 lane.
So lane-index definition, connector/internal exclusion and link-to-edge mapping are all innocent: with and without the exclusions
the per-link count is 0 on every link and seed. Including connectors/cross-link transitions changes nothing (0). The 0/0 "PASS (1.00)"
is a degenerate pass: the row cannot fail on cal6 single-lane data.

## 2. Non-degenerate oracle: the widened-link-7 run (multilane_lc_oracle.py)

`%TEMP%\opencode\multilane_lc\wide_seed{1,2,3}_traj.csv` already exist (link 7 widened to 2 lanes, VISSIM COM run, 30.1-330 s).
Counted with `count_lane_changes(vissim_rows(...))`:

| | seed 1 | seed 2 | seed 3 | mean |
|---|---:|---:|---:|---:|
| VISSIM, link 7 (only link with changes) | 9 | 9 | 18 | 12.0 |
| SUMO replay of VISSIM departures on `wide.net.xml`, hook OFF (w74ax 2.0) | 0 | 2 | 0 | 0.67 |
| SUMO replay, hook ON (`vissimW74LaneChange`) | 0 | 2 | 0 | 0.67 |

SUMO cal6 Poisson (frozen `after.rou.xml`, end=330, seeds 1-10) on the same widened net, hook off and on: 0 lane changes in all 10
seeds (the frozen cal6 net itself, the scoreboard's net, is single-lane so 0 by construction).

## 3. Corrected ratio and band

- Link 7: SUMO/VISSIM = 0.67 / 12.0 = **0.056** (replay); hook on = hook off, the hook changes nothing here.
- Pooled (the only link with VISSIM changes is 7): 0.056. Other links: 0/0, undefined.
- Poisson cal6 seeds 1-10 on the widened net: 0 / 12.0 = **0.0**.
- Band 0.5-2.0: **FAIL** (both). Note this is a *different network* than the one the scoreboard simulates; it says SUMO lane
  changing underproduces VISSIM by ~18x on a 2-lane link, not that the cal6 row fails.

## 4. Scoreboard-ready function (paste into tools/vissim; scoreboard not edited)

```python
def lc_count_multilane(vissim_csvs, sumo_fcds, link="7", band=(0.5, 2.0)):
    """Lane changes per 300 s on a multilane link. vissim_csvs: widened-net trajectory CSVs (seeds 1-3);
    sumo_fcds: FCD xml paths of SUMO runs on the same widened net. Returns (vissim_mean, sumo_mean, ratio, ok).
    Returns ratio=nan, ok=False when VISSIM mean is 0: a 0/0 is not a pass."""
    import multilane_lc_oracle as M
    v = [M.count_lane_changes(M.vissim_rows(p)) for p in vissim_csvs]
    s = [M.count_lane_changes(M.fcd_rows(p)) for p in sumo_fcds]
    mean = lambda cs: sum(n for c in cs for (l, _), n in c.items() if l == link) / len(cs) * 300 / 330
    lv, ls = mean(v), mean(s)
    r = ls / lv if lv else float("nan")
    return lv, ls, r, (not r != r) and band[0] <= r <= band[1]
```

Required to use it: a widened-net (`wide.net.xml`) VISSIM reference plus SUMO runs on it; the cal6 single-lane row should be
reported as "N/A (single-lane net)" rather than PASS.
