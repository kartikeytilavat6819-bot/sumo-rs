# Project1 node 1: merge collisions on the true-scale net

Setup: calibration 5 harness, copied to `%TEMP%\opencode\node1w` (frozen `corr.net.xml` / `corr.rou.xml`, the same
`sumo.exe` and `netconvert.exe`, `cal5.py` / `agg5.py` with only the paths changed). Runs are 0–330 s, step 0.1 s,
seeds 1–10, `--collision.action warn`. The metric is calibration 4's mean link MAE against VISSIM nosig seeds 1–3.

## 1. Baseline reproduced

| model | mean link MAE (sd seeds) | collisions (runs) | emergency brakes |
|---|---|---:|---:|
| secure-gap | 6.89 (0.50) | 57 (10/10) | 132 |
| FullModel | 6.70 (0.40) | 62 (10/10) | 143 |

Both match calibration 5 exactly, including the per-lane split (secure: `11_0` 38, `4_0` 9, `7_0` 7, `14_0` 3).

## 2. Mechanism

Three traced collisions (secure, seed 3, from FCD):

| collision | vehicles (internal lane) | 5 s before |
|---|---|---|
| `7_0`, t=97.0, gap −5.25 | `flow_10.4` (`:1_10_0`, 18→7) and `flow_5.5` (`:1_2_0`, 17→7) | both stand 3.6 m before the end of their internal lanes, start together and stay 0.13 m apart in position at the same speed. Both enter `7_0` at pos 0.23 |
| `11_0`, t=115.8, gap −5.22 | `flow_10.5` (`:1_0_0`, 19→11) and `flow_23.4` (`:1_8_0`, 16→11) | the same lockstep, about 3.3 m from the lane end. They enter `11_0` at 0.08 / 0.10 |
| `11_0`, t=127.8, gap −5.08 | `flow_23.5` (`:1_8_0`) and `flow_10.6` (`:1_0_0`) | they creep up side by side 0.04 m apart and enter one step apart |

What happens in each case: a queue forms on the outgoing lane. It starts behind the PT bus dwelling on `11_0` / `7_0`
and reaches into node 1. Every vehicle on a merging internal lane follows the same queue tail on the outgoing lane.
Because node 1 is `unregulated`, its links have no foe lanes, so `MSLink::getLeaderInfo` returns nothing and neither
vehicle sees the other. They stop at the same distance from the tail, pull away identically, and both move onto the
outgoing lane in the same step. Collisions are checked at that point, and the gap is about −5 m (a full overlap).

**C++ SUMO collides here too.** `MSNoLogicJunction::postloadInit` calls
`setRequestInformation(-1, false, false, {}, {})` on every link, which gives empty foe lanes. The SUMO documentation
also says that unregulated junctions do not detect conflicts inside the junction. A Rust-side leader search across
merging internal lanes would therefore not be faithful to C++, so I did not add one.

## 3. VISSIM semantics and the SUMO equivalent

- PTV manual: a passive conflict area has "no right of way" and "no impact on the vehicles". Nobody yields, and
  nobody brakes for crossing traffic.
- The oracle still shows ordered merging. On the connectors into 11 (10005/10013/10017) and into 7
  (10006/10016/10020), no time step in seeds 1–3 has slow vehicles (< 2 ft/s) within 15 ft of the end on two
  connectors at once. The waiting connector's queue head is ≥ 14.6 ft (10017) or ≥ 21 ft (10020) before the end,
  while 10013's head is at 2 ft. VISSIM vehicles do not enter an occupied merge. Crossers are ignored.
- The SUMO equivalent is a right-of-way junction whose `response` bits are all 0 (nobody yields) and whose `foes`
  bits hold only pairs that share a target lane. `MSRightOfWayJunction::postloadInit` takes foe internal lanes from
  `foes` and yielding from `response`, so this keeps C++ `getLeaderInfo`'s `sameTarget` merge logic without adding
  priority and without braking for crossers.

Variants (seeds 1–10, both models):

| net | secure MAE (sd) | FullModel MAE (sd) | collisions s / F | EB s / F | note |
|---|---|---|---:|---:|---|
| baseline `unregulated` | 6.89 (0.50) | 6.70 (0.40) | 57 / 62 | 132 / 143 | |
| V1 `priority` + `pass` on every connection | 12.74 (2.19) | 11.25 (1.84) | 0 / 0 | 132 / 208 | crossing foes kept, so vehicles brake for crossers on the junction (as in link7_yielding.md) |
| **V2 `right_before_left` + `pass`, foes = same-target only** | **8.44 (0.98)** | **8.08 (0.83)** | **0 / 0** | 48 / 85 | the fix |
| V2b: V2 logic on the frozen geometry | 8.45 (0.95) | 8.11 (0.92) | 0 / 1 | 51 / 94 | `right_before_left` re-shapes the two left turns (`:1_0_0` 28.9→30.4 m, `:1_6_0` 23.5→26.3 m), which does not matter |

`right_before_left` is used only because netconvert builds no internal junctions for it (`NBNode::needsCont`).
`priority` splits the 3→7 left turn at an internal junction. In the microsim the type only selects
`MSRightOfWayJunction`. With every response 0, nothing is right-before-left.

## 4. Result and the MAE miss

Collisions go from 57 / 62 to **0 / 0**. Mean link MAE rises from 6.89 / 6.70 to **8.44 / 8.08** (+1.55 / +1.38).
That is outside the 0.5 target. Pooled MAE: 6.77 / 6.53 → 7.29 / 6.98.

The loss sits on node 1's approaches (secure / FullModel): link 2 4.8→11.2 / 4.7→11.9, link 19 10.4→17.5 / 8.6→17.6,
link 18 4.5→11.2 / 4.2→11.2, link 3 (2 / 7 overlapping pairs) 8.7→18.1, link 8 4.5→7.9 (secure only), and link 13
+1.2. All other links are within ±0.5. The cause is queue storage. Before the fix, two vehicles shared one spot at
each merge, which is physically impossible. Now the queue behind the dwelling bus is single-file. SUMO's `sameTarget`
logic projects a foe's back onto ego's lane for the whole internal lane (for example, a foe 4.2 m from the end holds
ego 14.7 m from the end), so the queue spills onto 2, 18 and 19. In VISSIM the merge zone is only about 4.5–6.5 m
long and the queues on the separate connectors behind it overlap. VISSIM links 2 and 18 never stop, and connector
10005 (2→11) has no slow samples at all. The leftover error is therefore SUMO's merge geometry plus the bus queue
(the bus is outside this task). Tuning the foes to win the MAE back would bring back overlapping vehicles.

## 5. Code

`tools/vissim/build_scenario.py`:
- `passive_node_files()` writes `Project1_passive.nod.xml` (`type="right_before_left"`) and `Project1_passive.con.xml`
  (`pass="true"` on every connection of the passive nodes).
- `merge_only_foes()` clears the foe bits between links with different target lanes, and asserts every response is 0.
- `--netconvert` runs `netconvert -s NET -n nod -x con -o NET`, then `merge_only_foes()`.

The demand code is untouched. Checked on the scratch copies: the functions reproduce the V2 net byte for byte (apart
from the header), and a second pass is idempotent. `%TEMP%\opencode\project1_sumo` was not regenerated. No Rust
changed.
