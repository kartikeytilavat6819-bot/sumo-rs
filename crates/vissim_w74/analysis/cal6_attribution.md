# cal5 -> cal6 attribution (one change reverted at a time)

Repro (from the repo root; needs the cal6 harness in `%TEMP%\opencode\cal6w`):

```
python tools/vissim/cal6_attribution.py --self-test
python tools/vissim/cal6_attribution.py        # writes %TEMP%\opencode\cal6_attr; seeds 1-10 x VISSIM nosig seeds 1-3, window 30.1-330 s
```

The script was edited only to also print per-link MAE for links 7, 13, 17, 18 and the delta against the base run.
Base run reproduced the cal6 headline (5.49).

| variant (one change reverted) | pooled MAE mph | delta vs 5.49 | L7 | L13 | L17 | L18 |
|---|---|---|---|---|---|---|
| base (cal6) | 5.49 | 0 | 3.32 | 2.17 | 8.53 | 3.20 |
| regular arrivals instead of Poisson | 5.12 | -0.37 | 3.05 | 2.40 | 8.74 | 2.95 |
| single vtype instead of type mix | 5.44 | -0.05 | 3.36 | 2.19 | 8.30 | 3.21 |
| no curve speed caps | 5.15 | -0.34 | 3.17 | 2.04 | 8.18 | 2.81 |
| no connector edges | 15.80 | +10.31 | 4.11 | 19.88 | 18.97 | 10.69 |
| no bus decel / stops | 5.93 | +0.44 | 11.93 | 2.16 | 7.88 | 3.09 |

A positive delta means the reverted change was helping cal6; a negative one means it was hurting.

## Reading

- Only two changes helped: bus decel/stops (+0.44) and connector edges (+10.31).
- Poisson arrivals (-0.37), curve caps (-0.34) and the type mix (-0.05, within noise) made pooled MAE worse.
- Largest single contributor to the 6.89 -> 5.49 drop: the connector edges, by delta (+10.31 mph). That is not a credible attribution, because the ablated net is broken (L13 19.9, L17 19.0), not merely cal5-like. Among changes that behave sanely, bus decel/stops (+0.44 mph, almost all on link 7: 3.32 -> 11.93).
- The deltas do not add up: they sum to +10.04 mph against an observed drop of 1.40 mph (6.89 -> 5.49), a gap of 8.64 mph. Causes: the connector ablation is far outside the cal5 -> cal6 range, interactions between changes, and the cal5 6.89 being a different repo state with other changes not tested here. Ignoring connectors, the sum is -0.32 mph, i.e. the tested changes explain none of the 1.40 drop.
- Per-variant sd is about 0.2 mph (seed noise), so the type-mix delta is not distinguishable from zero.
