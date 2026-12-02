# Link 7: not a yielding problem. It is a missing bus at a PT stop

Date: 2026-12-02. Follows `project1_structural_fix.md` ("link 7: 19.65 mph MAE, needs conflict-area/priority behaviour").
Changed: `tools/vissim/build_scenario.py`, `tools/vissim/README.md`. No Rust changed. Nothing committed.

## 1. The diagnosis in the brief was wrong

**Link 7 is not an approach.** In `Project1.net.xml` edge `7` runs `from="1" to="6"`. It is an *exit* of node 1, fed by
`18→7` (`M`, right), `17→7` (`m`, straight) and `3→7` (`m`, left). Its downstream node 6 is a 1-in/1-out priority node
with no foes.

**VISSIM never yields in Project1.** All 63 `<conflictArea>` elements in `Project1.inpx` have `status="PASSIVE"`. There
are no `<priorityRule>` and no `<stopSign>`. Signal heads exist on 19/2/15/17/3/18/20/16, but the oracle runs with signals
off. VISSIM drivers therefore ignore every conflict at node 1. **SUMO is the one that yields**: node 1 is a `priority`
junction with 8 `m` links.

**What really slows VISSIM link 7.** `<ptStop no="2" lane="7 1" pos="0" length="12.192">` is on link 7, and
`<ptLine no="2">` (vehType 300 Bus, entry link 5, links `10018 17 10020 7 10024`, dest 22) stops there. In
`vissim_ref_60_nosig.csv` the bus enters link 5 at t=18.6 s, decelerates on link 7 from t=44 s and stands at
35.5 ft from t=48.3 s to the end. One car stops behind it at 5.6 ft, and more cars queue on connector 10020.

| VISSIM link 7 rows | n | mean speed (mph) |
|---|---:|---:|
| t < 44 s (before the bus) | 141 | 30.40 |
| t ≥ 44 s (bus dwelling + queue) | 278 | 0.68 |
| all | 419 | **10.68** |

SUMO drove link 7 at about 30 mph, the same as VISSIM before the bus. The scenario simply had no buses:
`build_scenario.py` ignored `<ptLines>`.

Dwell from the `.inpx`: `dwellTmDef="CALCULATION"`, `dwellTmIsAdd="true"`, `occup=40`, `alightPerc=1` (fraction,
like `complRate=1`), Bus `alightTm=1`, `clearTmPT=8` → 8 + 40·1 = 48 s. The oracle bus is still standing at t=60
(≥ 11.7 s observed), which is consistent.

## 2. What SUMO and the ported VISSIM code decide at node 1

- **SUMO (before):** priority junction. 15/16/17/19/20/3 are `m` and yield to `M` (18, 2). This explains the old
  link 16 error (21.6 mph): VISSIM drives straight through.
- **`priority_real.rs`** (`HandlePriorityTree`): never invoked, because Project1 has 0 priority rules.
- **`conflict_gap.rs`** (`CheckConflictAreaGap` / `HandleCrossing`): its yield/proceed result comes from the
  crossing-state classifier `FUN_18004db20`, which is still unported (an injected input). A `PASSIVE` area has no
  right-of-way relation for it to evaluate, so the port cannot decide anything here, and VISSIM does not need it to.
  Nothing in these modules supports "make link 7 yield".

## 3. Change (config/net facts only)

`build_scenario.py`:
1. **PT lines → SUMO buses.** One `vType vissimBus_<line>` per line: `vClass="bus"`, length 12.135 m (model
   "Bus - C2 Standard"), maxSpeed = mean of desSpeedDistr 25 (25–30 km/h), same W74 params as cars. One `<vehicle>`
   per departure inside the window: depart = `dep + entTmOffset + mean(entryTmDistr)` (line 2: 20 s, observed 18.6;
   line 1: 30 s). Route via the shared `route_seq` (moved out of the car loop, unchanged). Stop =
   `<stop lane="7_0" startPos="0.00" endPos="12.19" duration="48.0"/>`.
2. **Passive conflict areas → unregulated junction.** If every conflict area is PASSIVE, it writes
   `Project1_passive.nod.xml` with every SUMO junction that has more than one incoming lane (only node 1) as
   `unregulated`. README step 2b applies it: `netconvert -s Project1.net.xml -n Project1_passive.nod.xml -o Project1.net.xml`.
   The result is identical to the tested net. All lanes are unchanged except a 0.01 m re-trim of `10_0`. Re-running is
   idempotent.

Two of the choices were forced by a net bug found on the way (section 5):
- The stop keeps VISSIM metres (clipped to the lane), so the 12 m bus fits on edge 7. Scaling it to the shrunk lane
  (0–3.17 m) left the bus body on node 1 and gridlocked it (mean MAE 13.0).
- A stop is emitted only if the bus reaches it inside the window *at VISSIM scale* (entry + VISSIM path length /
  vmax). Line 2: 20 + 24.8 = 44.8 s (oracle: brakes at 44, stops at 48.3) → kept. Line 1: 30 + 34.3 = 64.3 s → its
  link-11 stop is dropped. The bus still drives its route. With the stop, SUMO's short net let it block link 11 at
  t≈45 s (link 11 MAE 32.9).

Rejected alternatives (10 seeds each, same harness):

| variant | mean MAE | link 7 | collisions | why rejected |
|---|---:|---:|---:|---|
| buses, priority node 1 | 12.46 | 2.46 | 0 | bus queue on node 1's internal lanes blocks crossers: links 6/8/9 at 26/18/15 |
| buses, connections `pass="true"` | 12.23 | 3.95 | 0 | SUMO still avoids crossers on the junction → same gridlock (8: 26.7) |
| buses, vType `jmIgnoreFoeProb=1, jmIgnoreFoeSpeed=100, jmIgnoreJunctionFoeProb=1` | 8.34 | 6.33 | 12 | worse than unregulated, more collisions |
| node 1 unregulated, no buses | 7.04 | 23.68 | 6 | link 7 unchanged |

## 4. Numbers

Setup as in `project1_structural_fix.md`: `cal3/sumo.exe`, step 0.1 s, seeds 1–10, `--collision.action warn`, flow
demand, calibration-3 metric (`compare_scenario.per_link_mae`). Driver and logs: `opencode/link7/var.py`, `v_*.log`.
"Before" uses `structfix/Project1_pre_pt.rou.xml` + `link7/Project1_pre_link7.net.xml` and reproduces the structural
fix exactly (8.73 ± 1.10, link 7 19.65).

| | before | after |
|---|---:|---:|
| **link 7 MAE (mph)** | **19.65 (10 seeds)** | **6.74 (10 seeds)** |
| mean link MAE | 8.73 ± 1.10 | **7.25 ± 1.02** |
| links with overlap in some seed | 18 | 16 (15, 22 lost) |
| collision warnings (10 seeds) | 0 | 5 (one each in seeds 3, 4, 6, 7, 9) |

Per link (mph, seeds with overlap in brackets):

| Link | before | after | | Link | before | after |
|---:|---:|---:|---|---:|---:|---:|
| 4  | 8.19 (10)  | 9.25 (10)  | | 13 | 3.98 (10)  | 5.21 (10)  |
| 5  | 6.87 (10)  | 9.00 (10)  | | 14 | 4.20 (9)   | 3.12 (9)   |
| 6  | 12.10 (10) | **5.29** (10) | | 15 | 32.09 (2) | – (0)     |
| 7  | 19.65 (10) | **6.74** (10) | | 16 | 21.63 (6) | **7.66** (6) |
| 8  | 7.09 (10)  | 7.04 (10)  | | 17 | 10.30 (10) | 12.36 (10) |
| 9  | 7.22 (10)  | 6.76 (10)  | | 18 | 4.89 (6)   | 12.33 (7)  |
| 10 | 9.48 (10)  | 8.41 (10)  | | 21 | 3.65 (10)  | 4.69 (10)  |
| 11 | 5.70 (7)   | 4.49 (10)  | | 22 | 8.77 (8)   | – (0)      |
| 12 | 6.26 (10)  | 5.82 (10)  | | 23 | 5.95 (10)  | 9.08 (10)  |

**Did other links break?** 9 links improved, and 6 and 16 improved strongly (no more false yielding at node 1).
7 got worse, and 15/22 lost overlap. Attribution from the isolating runs:
- **17 (+2.1), 18 (+7.4), 22 (no overlap):** bus 2's queue. In SUMO the bus stands on link 7 from t≈28–30 s instead of 48 s
  (net scale, section 5), so the queue on 17/18 starts 20 s early and nothing reaches 22 after that. Without the bus,
  unregulated alone gives 17 = 6.45, 18 = 4.15.
- **23 (+3.1):** bus 1 on 23 at t≈30–35 s in SUMO vs 48.6–59 s in VISSIM (bus 2 only: 23 = 6.50).
- **4, 5, 13, 21 (+1.0–2.1):** mostly the unregulated node itself (no buses: 9.23 / 8.34 / 5.21 / 4.69).
- **Collisions:** all are merges onto one lane at node 1 (e.g. seed 3, `flow_13.1`/`flow_5.1` on `4_0`, t=13.5 s, gap
  −0.49 m). `unregulated` turns off conflict handling inside the junction. VISSIM's passive areas allow the same in
  principle, but the oracle shows no overlap (no same-lane pair closer than 13 ft in any step), so these are a real
  SUMO-side deviation. They are warnings, not teleports.

## 5. Open: the SUMO net is 0.3048× the VISSIM geometry

Every Project1 edge is exactly 0.3048× its VISSIM link (median over 23 links: 0.3048; link 7: 100.3 m → 30.6 m; 13:
103.5 → 31.5). `.inpx` coordinates are metres (`fromLinkEndPt link="7" pos="99.37"`, oracle positions up to 318 ft ≈ 97 m),
but the import applies feet→metres on top. Travel times in SUMO are therefore ~3.3× too short. This is the residual
cause of the link 17/18/22/23 deltas above, and of the two `shortcut:`s in `pt_lines` (stop clipping, VISSIM-scale stop
gating). Fixing the import scale is the next step. After that, remove the gating and the clipping.

`shortcut:`s added in `build_scenario.py`: bus maxSpeed = distribution mean; entry time = mean of `entryTmDistr`;
boarding and door delays ignored in the dwell; stop gating until the net scale is fixed; `passive_nodes` handles only the
all-passive case.
