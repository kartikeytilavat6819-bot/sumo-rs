# Project1 node 1: merge collisions under the adopted Poisson demand

Date: 2026-12-02. Changed: `tools/vissim/build_scenario.py` (node-1 junction setup), plus a one-line connector mapping in
`tools/vissim/dense_validation.py` and the step text in `tools/vissim/README.md`. No Rust was changed. Nothing is
committed. `%TEMP%\opencode\project1_sumo` and the `p1demand` / `node1w` harnesses were not modified.

## Setup

Scratch dir: `%TEMP%\opencode\node1p\`.
- `run.py` is `p1demand\run.py` with the variants swapped for nets. It uses the same frozen `sumo.exe` (md5 `ac7b872a…`, read in
  place), the same `after.rou.xml` (the adopted demand: `exp()` flows, the type mix, `departSpeed="desired"`) and the same metric
  code. `agg.py` adds a per-lane count of collisions and emergency brakes.
- Nets: `base` = calibration-4 net (node 1 `unregulated`, md5 `1d63771f…`). `v2` = the node-1 fix from node1_collisions.md
  (`node1w\frozen\v2.net.xml`, `right_before_left` + `pass`, same-target foes only). `s1` = this change (see below).
- Runs: seeds 1–10, secure-gap, `-b 0 -e 330 --step-length 0.1 --collision.action warn`, flows to 330 s. The metric is the
  calibration-4 mean link MAE over 22 links against VISSIM nosig seeds 1–3 (t 30.1–330).

## Results

| net | mean link MAE (sd seeds) | collisions (runs) | per lane | emergency brakes |
|---|---:|---:|---|---:|
| `base` (adopted, unregulated node 1) | **5.82** (0.84) | **87** (10/10) | `11_0` 45, `4_0` 27, `7_0` 11, `14_0` 4 | 159 |
| `v2` (node1_collisions.md fix) | 7.25 (1.04) | 0 (0/10) | – | 68 |
| **`s1` split node (this change, builder output)** | **6.07** (0.95) | **0** (0/10) | – | 77 |
| `s1` with connector shapes from a `priority` node | 6.16 (1.01) | 0 (0/10) | – | 75 |

The base row reproduces project1_demand.md exactly (87 collisions, 5.82, 159 EB).
**Target: met.** 0 collisions in 10 seeds, and MAE 6.07 ≤ 6.12 (+0.25 over the adopted demand). The margin is thin: the
last row costs another 0.09 mph just from a different connector geometry (see "Geometry").

Per-link MAE where any variant moves by ≥ 0.3 mph (the other 7 links stay within ±0.3):

| link | 2 | 3 | 4 | 5 | 8 | 11 | 13 | 15 | 16 | 17 | 18 | 19 | 20 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| base | 4.93 | 10.68 | 6.58 | 3.61 | 3.58 | 4.81 | 2.67 | 4.48 | 9.12 | 8.89 | 3.71 | 11.05 | 5.29 |
| v2 | 14.09 | 13.14 | 5.52 | 5.15 | 6.11 | 5.18 | 5.60 | 5.10 | 9.57 | 10.81 | 5.35 | 17.34 | 7.30 |
| s1 | 7.66 | 10.67 | 5.52 | 4.11 | 3.52 | 5.12 | 2.88 | 5.35 | 9.35 | 9.39 | 3.82 | 11.67 | 5.51 |

## 1. No collisions remain on `v2`, but it costs 1.43 mph

The `v2` net already removes all 87 collisions under Poisson demand, so there were no collisions left to trace (step 3).
The problem is MAE: 5.82 → 7.25, a miss of 1.13 against the target. The loss sits on node 1's approaches, as it did under the
calibration-4 demand: link 2 +9.2, 19 +6.3, 13 +2.9, 8 +2.5, 3 +2.5, 20 +2.0.

Traced from FCD (`v2`, seed 1). Link 2 is at 2.7–11.9 mph from 90 s to 210 s, long after the bus on `11_0` has left its
stop. At 120 s, `flow_13.8` (route 13→2→11) stands at the end of `2_0` (pos 21.21 of 21.31, v 0). It waits for the
16→11 queue on `:1_8_0`, which crawls behind `pt_1_0` (maxSpeed 7.64 m/s, like VISSIM's 17 mph). `flow_13.9`, which goes
straight on to 4 via a separate internal lane (`:1_5_0`), is stuck behind it, and so is everything on 2 and 13.

Why it waits: in `MSLink::getLeaderInfo`, a vehicle on a same-target foe lane is projected onto ego's lane by distance to the
merge point, `gap = distToCrossing − minGap − leaderBackDist`. Merging is therefore strictly single file across the whole
internal lane. The merge points (`computeDistToDivergence`: where the lane centre lines come within 2.5 m) lie 5–20 m before
the lane ends (for example, `:1_4_0` merges with `:1_8_0` 11.6 m before its end, which is 10.4 m from its start). A stopped
queue on the 29 m `:1_8_0` therefore holds a 2→11 car on `2_0`, because it may not enter until its distance to the merge exceeds
the queue tail's. `MSVehicle::checkLinkLeader` then lets it drive only to the stop line (`v = MAX2(v, lastLink->myVLinkWait)`).

## 2. Port check against C++

The Rust code is faithful at every step of this mechanism, so it is not a port bug:
- `ms_link.rs::get_leader_info` against `MSLink.cpp` 1598–1925: `sameTarget` / `sameSource`, `inTheWay`, the "foe will not
  pass" filter, the `leaderBackDist2` mismatch correction and the gap formula all match line by line.
- `ms_link.rs` merge branch of `set_request_information` (`DIVERGENCE_MIN_WIDTH` 2.5, `CONFLICT_DUMMY_MERGE`) and
  `compute_dist_to_divergence` against `MSLink.cpp`: same. `MIN3` is written as nested `min2`, which gives the same value.
- `MSVehicle::checkLinkLeader` / `isLeader`: the stop-line clamp and the entry-time ordering are standard behaviour.
- An independent Python version of `computeDistToDivergence` (`node1p\lbc.py`) gives the merge points quoted above for all
  24 merging pairs.

## 3. What VISSIM does instead

VISSIM queues behind the same bus (stop at 12 m on link 11, 50 s dwell, then about 17 mph). In seed 2, from 70 s to 110 s,
connector 10013 (16→11) holds 5–6 stopped vehicles and connector 10017 (19→11) holds 2–3 at the same time. **The two queues
stand side by side** on separate connectors. Only the merge zone at the connector ends is used one vehicle at a time (the
oracle check in node1_collisions.md). Link 2 keeps moving (seed 1, 145 s: a vehicle on 2 at 35 mph). The 2→11 car waits *on*
connector 10005, 54–66 ft in, so it does not block link 2.

SUMO can only hold side-by-side queues on separate normal edges. Inside one junction, every merging internal lane is
coupled single file over its whole length. Node 1's internal lanes are 12–41 m long, because they are the VISSIM connectors.

## 4. Fix: split the passive node into connector edges

`split_passive_nodes()` in `build_scenario.py` (replaces `passive_node_files()`). It runs in `--netconvert` mode right after the
import:
1. `netconvert -s NET -n Project1_split_unreg.nod.xml -o NET --plain-output-prefix Project1_split`. This makes node 1
   `unregulated`, the connector geometry the adopted demand was measured on, with no internal-junction split of the left
   turns, and writes plain files.
2. In the plain files, node 1 is replaced by a diverge node `d<from>` at each incoming link's end, one edge `c<from>_<to>`
   per connection with the internal lane's shape, speed and width, and a merge node `m<to>` at each outgoing link's start.
   Connections carry the internal lane's speed, so netconvert does not re-limit the curve speeds.
3. Rebuild with the options netconvert records for a `.net.xml` input (`NET_OPTS`). Merge nodes are `right_before_left` with
   `pass` (all responses 0, nobody yields; every foe merges into the same lane). `merge_only_foes()` now only checks that.
4. `with_connectors()` inserts the `c<a>_<b>` edge into every flow and PT route. The routes otherwise match the old
   builder's output exactly.

Result: connector queues stand side by side on the `c…` edges. The C++ `sameTarget` logic couples vehicles only on the merge
internal lanes (`:m11_*` 7.7–8.0 m; `:m7_*` 10–16 m; `:m14_*`/`:m4_*` 8–27 m where the connectors merge at a shallow angle).
FCD, seed 1, 120 s: `flow_13.8` (2→11) is on `:m11_1_0` ahead of the stopped `flow_23.4` at the end of `c16_11` while
`flow_13.9` (2→4) drives on. Crossing connectors do not interact, the same as VISSIM's passive conflict areas. Merges stay
collision-free.

Checked: the builder run on scratch copies (`node1p\bld.py`, NET/OUTDIR redirected) gives a net identical to the measured
`s1` apart from the header, and the same routes. A plain `build_scenario.py` (without `--netconvert`) on an already-split net
picks up the `c…` edges from NET.

### Geometry

Connector lengths against VISSIM's polylines (sum of |diff| over the 12): unregulated shapes 39.6 m, `priority` shapes 40.8 m.
They differ only on the two left turns (3→7: VISSIM 23.57, unregulated 23.51, priority 26.33 over two lanes; 19→11: 31.85 /
28.93 / 30.39). I kept the unregulated shapes because they are the adopted demand's geometry, so the MAE change isolates the
junction logic. With the `priority` shapes of a fresh import the MAE is 6.16, just over the target.

## Left open

- Link 2 is still 2.7 mph worse than the overlapping baseline (7.66 vs 4.93). The diverge internal lanes at `d2` are 16–17 m
  long, and with `c2_11` at 0.2 m, a 2→11 car waiting for the merge stands on `:d2_0_0` / `c2_11`. Link 19 is +0.6.
- Most `m4` / `m7` / `m14` merge lanes (10–27 m) are longer than VISSIM's merge zone (about 5 m, node1_collisions.md).
  Using VISSIM's connector polylines and their `toLinkEndPt` offsets (0.3–3.8 m into the target link) would be the faithful
  next step. That needs the link ends re-cut at the connectors' `fromLinkEndPt` positions.
- Diverge nodes have no foes. A car waiting on `:d2_0_0` and a 2→4 car on `:d2_1_0` can overlap where the lanes have not yet
  separated (SUMO checks collisions per lane, so this is not counted). VISSIM connectors behave the same way.
- Not re-run: FullModel, signalized runs, and the `project1_sumo` regeneration itself.
