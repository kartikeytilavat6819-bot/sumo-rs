# VISSIM curve-speed (radiusEffect BRAKE) import for Project1

## Change

`tools/vissim/build_scenario.py` (the builder that makes the Project1 net; the Rust `ni_importer_vissim.rs` is not
used by it and was not touched):

- `curve_speed(pts, radius)`: linear interpolation of a VISSIM curve-speed function (x radius m, y km/h), clamped at the ends.
- `curve_caps(root)`: for every connector link (has `fromLinkEndPt`) with `radiusEffect="BRAKE"` polyline points that carry
  `rad`, the car function (`vehicleType 100` -> `desCurveSpeedFunc` 1) evaluated at the **minimum** BRAKE radius.
- `apply_curve_caps(net_text, root, lane_kmh)`: sets the `speed` of the connector's internal lane (connection `via` of
  from->to), or of the `c<from>_<to>` edge lane on a split passive node, to that cap when it is below the 58 km/h lane
  speed. Called in `main()` after `merge_only_foes`. Nothing else in the net changes (lane-speed diff vs the uncapped
  net: only the capped lanes).
- Check: two asserts at the top of `main()` (the file has no separate test file; `sumo_core` Rust was not touched, so
  I did not run `cargo test` — the AGENTS compile ban for writers applies): 8.603621 km/h at 5 m, and 8.857 m ->
  14.62 km/h = 9.08 mph.

## 3. Connectors capped in Project1.inpx: 11

| connector | cap km/h | mph |
|---|---:|---:|
| 10005 | 16.98 | 10.6 |
| 10006 | 14.29 | 8.9 |
| 10011 | 11.54 | 7.2 |
| 10012 | 16.67 | 10.4 |
| 10013 | 51.92 | 32.3 |
| 10016 | 29.25 | 18.2 |
| 10017 | 14.64 | 9.1 |
| 10021 | 11.52 | 7.2 |
| 10022 | 27.10 | 16.8 |
| **10023** | **14.62** | **9.1** |
| 10024 | 26.28 | 16.3 |

## 1. Replay check (nosig replay, seeds 1-3, same frozen net with / without the caps)

The replay uses the frozen unsplit `p1demand/frozen/net.xml` (its routes have no `c<a>_<b>` edges), so I applied
`apply_curve_caps` to it (`replay_nosig/net_cap.xml`). Before = the frozen net. Scripts: `replay_nosig/run_cap.py`,
`run_lane.py` (copies of `run.py`; lane `:10_0_0` kept separate). Rebuilding the full split net also works
(`python tools/vissim/build_scenario.py --netconvert ...`: same 11 caps).

| metric | VISSIM | before | after | target |
|---|---:|---:|---:|---|
| mean speed on connector 10023 (`:10_0_0`), sg, s1/s2/s3 [mph] | 11.75 / 12.04 / 12.10 (12.0) | 26.09 / 25.99 / 25.90 | 8.49 / 8.47 / 8.44 | within 3 of 12.0: **missed (-3.5)** |
| same, FullModel | | 26.09 / 26.00 / 25.91 | 8.47 / 8.28 / 8.41 | |
| link 12 speed diff SUMO-VISSIM, per sample [mph], sg / fm | 0 | +9.5 / +9.8 | -0.6 / +1.3 | within 4: met |
| link 21, sg / fm | | +2.5 / +2.4 | -9.3 / -7.4 | |
| link 22, sg / fm | | +8.1 / +7.8 | -3.5 / -2.6 | |
| mean link MAE (calibration-4), sg, s1/s2/s3 | | 4.25 (4.12/4.66/3.96) | 4.31 (4.09/4.97/3.87) | must not rise: **sg +0.06** |
| mean link MAE, FullModel | | 3.94 (4.03/4.13/3.68) | 3.88 (3.94/4.15/3.55) | fm -0.06 |
| collision warnings, sg / fm (3 seeds) | | 17 / 17 | 26 / 24 | |

(The sign is SUMO minus VISSIM here, over all matched (vehicle, time) samples; the earlier -12.5 was VISSIM minus SUMO per
matched same-exit pair, so the numbers are not identical in definition.)

## Verdict

- Link 12 target met; the 10023 slowdown is imported (26 -> 8.5 mph) but now 3.5 mph **below** VISSIM, not within 3.
  The cap uses the minimum radius (8.86 m, 9.1 mph) for the whole connector, whereas VISSIM brakes only through the tight
  part and speeds up where the radii reach 26-63 m (connector mean 12.0 mph). A per-point cap (speed at each polyline
  segment's radius) should close it; not done, as the task asked for the minimum-radius cap.
- Overcorrection downstream: link 21 is now 7-9 mph slower than VISSIM (SUMO leaves the curve at ~9 mph and the 21
  edge is short), link 22 -3 mph, and collision warnings rise (17 -> 26). sg link MAE is 0.06 worse, fm 0.06 better.
- Not committed; STATUS.md untouched.
