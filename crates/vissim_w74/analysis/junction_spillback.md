# Junction / stub spillback on the 8 signal links (signals-on replay)

Date: 2026-12-02. Follow-up to `sigon_link_speed.md`. **No repo edits.** Target not met: pooled served ratio
SUMO/VISSIM 0.62 -> 0.71 (best variant tried), not 0.85. No `build_scenario.py` change, because the cause is not a
net-modelling error (section 3).

## 1. Why cars wait on `:5_0` and the other internal lanes

Not a junction rule. Facts from the replay net `sig_stop.net.xml` and FCD:

- Junctions 0, 3, 5, 8 (the feeders of the signal links) are `priority`, each with 2 internal lanes and
  `foes="00" response="00" cont="0"` on both requests. Single in-lane, no foes, no `pass`/`keepClear` on these links
  (the only TLS links are the 8 approach edges into junction 1). No junction-block rule can hold a car there.
- Probe `leader_probe.py`: of all samples where a car stands (< 0.3 m/s) on an internal lane feeding one of the 8
  signal edges, **100 % / 88 % / 99 % (seeds 1/2/3) have a leader < 15 m ahead** (same internal lane or the signal edge
  it feeds). Mean front-to-front spacing 11.5 m. So the car waits in the car-following queue, whose tail reaches back
  past the stub.
- Standing spacing (cars < 0.1 m/s, same edge, consecutive, < 15 m): **VISSIM 6.4 m, SUMO 10.7 m** (seeds 1-3 all within
  0.2 m). The 22 m stub plus the 4-6 m internal lane holds about 2 SUMO cars versus 3-4 VISSIM cars. Queues therefore
  spill back through the junction onto edge 6 (66.8 m), and the cars also creep: `v59`/`v35` close a 8-9 m gap at
  0.03-0.1 m/s for 30 s or more, so the queue never compacts (Wiedemann `following`/`fullspeed` approach, see
  `queue_discharge_headway.md` section 4).
- SBT veh 33 (seed 1) in this reproduction: it dwells **1.8 s** on `:5_0_0` and **~50 s on edge 6** (6_0 pos 1.4 m at 108 s,
  65 m at 156 s, 0.5-1.5 m/s) behind `v28`/`v29`/`v34` standing on `16_0` (stop line 21.3 m, red 108-147 s). It enters
  link 16 at 160 s. VISSIM's veh 33 passes link 16 at 106.4 s because SG8 is green 91-123 s there and its queue is shorter;
  SUMO's SG8 green ends at 104.5 s (gap-out) and the next one starts at 147 s. So the "wait on `:5_0`" is the queue tail
  extended over `:5_0` and edge 6, not the junction lane itself.

## 2. Net geometry check against the .inpx

| item | .inpx | SUMO net |
|---|---|---|
| link 6 / edge 6 | 66.8 m | 66.80 m |
| connector 10009 / `:5_0` | 5.66 m | 4.22 m |
| link 16 / edge 16 (to stop line) | 25.47 m (head 22.32) | 22.32 m (trimmed) |
| link 15 / edge 15 | 25.47 m (head 22.00) | 22.00 m |

Storage matches within about 1.4 m, so there is no net-modelling error to fix in `build_scenario.py`.

## 3. Experiment: vehicle length and `minGap`

The replay `vissimCar` type has SUMO defaults (length 5 m, `minGap` 2.5 m). SUMO's Wiedemann subtracts `minGap` from
the gap it is given, VISSIM W74 has no `minGap` (standstill = ax). The `.inpx` car mean length is 4.483 m.

| variant | pooled served V / S | ratio | mean feed s V / S | internal-lane visits > 10 s (s1/s2/s3) | veh 33 on `:5_0_0` |
|---|---|---|---|---|---|
| before (defaults) | 354 / 220 | 0.62 | 4.65 / 7.97 | 17 / 20 / 17 | 1.8 s |
| `minGap="0"` | 354 / 250 | 0.71 | 4.65 / 7.81 | 16 / 19 / 17 | 8.5 s |
| `minGap="0" length="4.483"` | 354 / 251 | 0.71 | 4.65 / 8.07 | 16 / 22 / 20 | 7.6 s |

`minGap=0` recovers about 30 of the 134 missing vehicles; the remaining gap is the Wiedemann creep and the signal
timing (SUMO greens end earlier, all-8 SG agreement 0.22-0.50). I did not put `minGap=0` into `build_scenario.py`:
it is a car-following parameter, not a net fix, it would change the already calibrated no-signal harness, and it
changes Wiedemann's collision threshold (`collisionMinGapFactor` * `minGap`, `fullmodel_collision_fix.md`). Seed 3 has a
collision/teleport in both the before and the `minGap=0` run (`v41_95.0` vs `v37_70.0` on 7_0), so it is not new.
The veh 33 target (< 10 s on `:5_0`) is met in all three variants, but the 50 s wait is on edge 6, so it does not
show the problem is solved.

## 4. Per-link served vehicles (window 30.1-330.1 s)

| link | seed | VISSIM | SUMO before | SUMO `minGap=0` |
|---|---|---|---|---|
| 19 WBL | 1 | 8 | 4 | 4 |
| 19 WBL | 2 | 11 | 7 | 5 |
| 19 WBL | 3 | 5 | 4 | 2 |
| 2 EBT | 1 | 27 | 12 | 12 |
| 2 EBT | 2 | 27 | 17 | 18 |
| 2 EBT | 3 | 25 | 16 | 18 |
| 15 SBL | 1 | 8 | 7 | 7 |
| 15 SBL | 2 | 4 | 4 | 4 |
| 15 SBL | 3 | 5 | 3 | 4 |
| 17 NBT | 1 | 20 | 13 | 21 |
| 17 NBT | 2 | 23 | 19 | 21 |
| 17 NBT | 3 | 31 | 19 | 25 |
| 3 EBL | 1 | 3 | 2 | 2 |
| 3 EBL | 2 | 3 | 3 | 3 |
| 3 EBL | 3 | 4 | 2 | 2 |
| 18 WBT | 1 | 23 | 14 | 15 |
| 18 WBT | 2 | 20 | 12 | 12 |
| 18 WBT | 3 | 26 | 17 | 13 |
| 20 NBL | 1 | 5 | 5 | 5 |
| 20 NBL | 2 | 3 | 2 | 3 |
| 20 NBL | 3 | 3 | 3 | 3 |
| 16 SBT | 1 | 25 | 12 | 19 |
| 16 SBT | 2 | 27 | 13 | 14 |
| 16 SBT | 3 | 18 | 10 | 18 |
| **pooled** | | **354** | **220** | **250** |

Feed time = mean seconds from the last sample on the upstream real edge to the first sample on the link
(`link_diag.cross_and_feed`; same definition as `sigon_link_speed.md`).

## 5. Repro

Scratch dir `%TEMP%\opencode\sig_replay\` (bash; `sumo.exe`, `sig_stop.net.xml` already there). `replay_sp.py` is
`replay_fcd.py` plus env `VTX` (extra vType attributes) and `XTAG` (output tag); `link_metrics_sp.py` and
`link_diag_sp.py` read `XTAG`.
```
export NETF=sig_stop.net.xml
python replay_sp.py 1 2 3                                       # before (XTAG defaults to _sigfcd, fcd_s{N}_sigfcd.xml)
XTAG=_mg0  VTX='minGap="0"' python replay_sp.py 1 2 3
XTAG=_mg0l VTX='minGap="0" length="4.483"' python replay_sp.py 1 2 3
XTAG=_mg0 python sp_summary.py        # per-link served, pooled ratio, feed time, internal-lane dwell, veh 33
XTAG=_mg0 python leader_probe.py      # standing samples on internal lanes with a leader < 15 m ahead
```
Each replay takes about 20 s per seed. The before run reproduces 354 / 220 exactly.

## 6. What would close it

The pooled ratio needs VISSIM-like standing spacing (6.4 m) and fast queue compaction. That is the W74 car-following
approach/creep behaviour (`MSCFModel_Wiedemann`, `queue_discharge_headway.md` section 4) plus the SG green lengths, not
the junction or the net. Do not tune `minGap` or the stub lengths to this table.
