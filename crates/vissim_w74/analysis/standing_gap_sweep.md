# Standing gap sweep: vType settings vs standing spacing and served ratio (signals-on replay)

Date: 2026-12-02. Follow-up to `junction_spillback.md`, `sigon_link_speed.md`, `queue_discharge_headway.md`.
**No repo edits.** Result: **target not met.** No variant has standing spacing within 1 m of 6.4 m *and* pooled served
ratio >= 0.85. Best ratio 0.794 (variant D, spacing 4.5 m, so it fails on spacing). Best spacing with sane physics is 7.7 m
(variant A, ratio 0.777).

## 1. What sets the standing spacing

Front-to-front standing spacing in the replay is `dx = gap + length` against the Wiedemann band `abx = ax + bx(v)`
(`mscf_model_wiedemann.rs` `following_band`, `v`). At v = 0, `bx = 0`, so the car settles near `abx = L + w74ax`
(secure-gap mode, `vissimW74=true`) plus whatever SUMO's `minGap` adds. The `.inpx` (`Project1_metres.inpx`,
driving behavior 1) gives `w74ax=2`, `w74bxAdd=2`, `w74bxMult=3`, `standDist=0.5`, `minFrontRearClear=0.5`, car mean length
4.483 m. So VISSIM's 6.4-6.5 m is `4.483 + 2`. The replay `vissimCar` has `w74ax=2` already (matches), but SUMO defaults `length=5`
and `minGap=2.5` add 3 m, and the creep (`fullspeed` capped by `myMinAccel`, `queue_discharge_headway.md` section 4) leaves about
1.2 m more.

Skipped (already listed in `junction_spillback.md` section 3): `minGap="0"`, `minGap="0" length="4.483"`. Their spacing was not
measured there, so I measured it on the existing FCD (rows `mg0`, `mg0l`). Not varied: `w74ax/bxAdd/bxMult` (already equal to
the `.inpx`; changing them would be fitting) and `tau` (Wiedemann ignores it).

## 2. Results (seeds 1-3, pooled)

Metrics (script `sw_metrics.py` in scratch): standing spacing = cars < 0.1 m/s, same edge, consecutive, < 15 m, window
30.1-330.1 s, internal lanes excluded; discharge headway = mean gap between consecutive stop-line crossings < 6 s apart on
the 8 signal edges (`link_diag.cross_and_feed`); served = `link_metrics.metrics` summed over 8 links; collisions = count of
"collision" lines in the SUMO log.

| variant | vType change | standing spacing m (V / S) | green headway s (V / S) | served V / S | ratio | collisions (s1/s2/s3) |
|---|---|---|---|---|---|---|
| base | defaults (L 5, minGap 2.5) | 6.52 / 10.76 | 2.46 / 4.29 | 354 / 220 | 0.621 | 0 / 0 / 1 |
| mg0 (listed, measured here) | `minGap=0` | 6.52 / 8.16 | 2.46 / 3.89 | 354 / 250 | 0.706 | 0 / 0 / 1 |
| mg0l (listed, measured here) | `minGap=0 length=4.483` | 6.52 / 7.66 | 2.46 / 3.83 | 354 / 251 | 0.709 | 0 / 0 / 1 |
| A | mg0l + `accel=3.0` (VISSIM desired accel at 0 km/h, `queue_discharge_headway.md` s6) | 6.52 / 7.68 | 2.46 / 3.64 | 354 / 275 | 0.777 | 0 / 0 / 1 |
| B | `minGap=0.5 length=4.483` (`standDist=0.5`) | 6.52 / 8.14 | 2.46 / 3.86 | 354 / 255 | 0.720 | 0 / 0 / 1 |
| C | mg0l + `vissimW74FullModel=true` | 6.52 / **4.51** | 2.46 / 3.92 | 354 / 256 | 0.723 | 0 / 0 / 1 |
| D | mg0l + `accel=3.0` + `vissimW74FullModel=true` | 6.52 / **4.52** | 2.46 / 3.71 | 354 / 281 | **0.794** | 0 / 0 / 0 |

(The V columns are the same in every row: spacing 6.52 here against the 6.4 quoted earlier, because earlier notes used a slightly
different window.) Base reproduces 354 / 220 exactly.

## 3. Reading

- Spacing falls from 10.8 to 7.7 m with `minGap=0`, `length=4.483` (explains 3.1 of the 4.3 m gap). The last 1.2 m above
  `L + ax = 6.48` is the Wiedemann creep: cars stop at `dx` somewhere inside the `abx..sdx` band instead of at `abx`
  (`fullspeed` accel is `min(myMinAccel, ...)`, so they approach `abx` slowly and the queue never compacts, as in
  `queue_discharge_headway.md`). Spacing stays 1.2 m above the 1 m tolerance in A, B (8.1) and mg0l.
- `accel=3.0` is the only change that moves the served ratio a lot (0.709 -> 0.777), and headway 3.83 -> 3.64 s.
  It does not touch spacing.
- FullModel (C, D) gets the standstill to 4.5 m front-to-front, which is gap ~0 for a 4.483 m car, not 6.4 m: the
  `ControllerParams.min_gap = 0.5` / ax path in `follow_speed` lets cars queue bumper to bumper (n standing samples 90 k vs
  22 k). It over-compacts, so spacing is 1.9 m *under* target, and D's 0.794 would come with unphysical gaps. I did not accept D
  as a pass.
- Headway stays 3.6-3.9 s against VISSIM 2.46 s in every variant, so the standing gap is not the only cause; the discharge start
  (2nd-3rd car at 0.5 m/s^2) remains as in `queue_discharge_headway.md` section 4.

## 4. Why not met, and what would

Evidence says the remaining gap is not a vType attribute. (1) The vType value that matches VISSIM spacing (`L + ax = 6.48`) is
already reachable only with `minGap=0`; (2) the residual 1.2 m and the 1.2 s headway excess come from SUMO's Wiedemann
approach/creep (`fullspeed` + `myMinAccel`), a C++ model term that is not a vType parameter; (3) the FullModel path overshoots
the other way. Closing it needs the decompiled W74 standstill/start-up behaviour as the follower in secure-gap mode
(`queue_discharge_headway.md` section 6a), or a FullModel standstill gap tied to `ax` rather than `min_gap = 0.5`.
Do not set `minGap=0` in `build_scenario.py` without the collision-threshold caveat in `junction_spillback.md` section 3.

## 5. Repro

Scratch `%TEMP%\opencode\sig_replay\` (bash). `replay_sw.py` = `replay_sp.py` plus env `VPAR` (extra `<param>` children
inserted into the `vissimCar` vType). Seed 3 teleport (`v37_70.0` vs `v41_95.0` on 7_0, t = 161.1) occurs in base and A-C.
```
export NETF=sig_stop.net.xml
XTAG=_swA VTX='minGap="0" length="4.483" accel="3.0"' python replay_sw.py 1 2 3; XTAG=_swA python sw_metrics.py
XTAG=_swD VTX='minGap="0" length="4.483" accel="3.0"' VPAR='<param key="vissimW74FullModel" value="true"/>' python replay_sw.py 1 2 3
```
Caveats: do not run two replays at once (fixed `tls.xml` / `det01.xml` names; my first B/C/D attempt collided and was rerun
alone). An early D attempt with `emergencyDecel=4.0` was invalid (< `decel` 4.5) and was dropped. Only 3 seeds, 300 s; the
served-ratio differences of about 0.03 between B, C and mg0l are within seed noise (collisions/teleports 0-1).
