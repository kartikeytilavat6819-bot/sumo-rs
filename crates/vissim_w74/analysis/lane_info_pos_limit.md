# `LaneInfo::pos_limit`: what it is, and porting it

Date: 2026-12-02. Follows `lanechange_reserve.md` §4. Before this change, the SUMO adapter mapped `pos_limit` to
`LaneQ::length`, so `pos > pos_limit` never held and W74 never wished a lane change.

## Sources and build

- Simulation.dll **2025** (the build VISSIM runs here): `D:\ptv-re\decomp\Simulation2025\functions\`.
  - `0x1801c8d70` is the 2025 twin of 2027 `FUN_180211380`. Both have the same signature and the same calls.
  - `0x1801c8f80` is `AktSpurInfo` (its assert names `struktur.cpp`, `AktSpurInfo(...)`).
  - `0x1801453b0` is `CVehicleLaneInfoConcretizer::Concretize` (2027: `0x180189990`).
  - `0x180198220` is `WunschSpwRichtung` (2027: `0x1801db2a0`).
- `CLaneChangePositionDistribution` and `CLaneInformation` live in **Op.dll**, which has no decompile. I
  disassembled the 2025 `C:\Program Files\PTV Vision\PTV Vissim 2025\Exe\Op.dll` with capstone, using its exports
  and the `.pdata` function ranges. The disassembly scripts are scratch files and are not committed.
- Constants were read from the 2025 Simulation.dll: `DAT_180469d58 = 0.5`, `DAT_180469e70 = 5.0`,
  `DAT_180469d08 = 0.1`, `DAT_1805ab190 = 200.0` (the `AktSpurInfo` look-ahead, at most 20 elements).

### 2025 vs 2027 differences (the 2025 behaviour is ported)

| | 2025 | 2027 |
|---|---|---|
| `CConcreteLaneInformation` | `+0` value, `+8` **pos_limit**, `+0x10` direction byte | `+0` value, `+8` new field (`next[+8] - offset`), `+0x10` **pos_limit**, `+0x18` direction byte |
| `Concretize`, fixed distance | `pos_limit = dist.base` (`+8`) | `ComputeFixedLaneChangePosition()` (not in the 2025 Op.dll, not decoded) |
| concretizer on the vehicle | `+0x9a8` | `+0x9c8` |
| refine step | `0x1801c8d70` | `0x180211380`: same arithmetic, also copies the new `+8` field |

`WunschSpwRichtung` 2025 reads `pos_limit` at `+8` (`dStack_1a0 - reserve < pos`). Its logic is the same as the
2027 port (`wunsch_spw_richtung`). Only the offsets moved.

## What computes `pos_limit`

### 1. Op.dll builds a `CLaneInformation` per from-link lane (fixed when the network loads)

`CLaneInformation`: `+0` value, `+8` default `CLaneChangePositionDistribution` (24 bytes), `+0x20` map of
per-vehicle-type distributions, `+0x28` flag, `+0x29` direction byte, `+0x2a` lane-offset word.

`CLaneChangePositionDistribution` = `{+0 CDistanceDistribution* (null = fixed), +8 base, +0x10 scale}`:

- `CreateFromFixedValue(d, pos, s)` @0x180056bb0 → `{null, pos - d*s, 1.0}`
- `CreateFromDistanceDistribution(D, pos, s)` @0x180056be0 → `{D, pos, s}`
- `GetPositionForPercentile(p)` @0x180056d30 → `base - D.Quantile(1 - p) * scale`, or `base` when fixed

Op.dll `0x180041fd0` (name not recovered) fills the info of a from-link lane that the connector does **not**
start from. It reads the connector `CLink` at `+0x128`, `+0x130`, `+0x138` and `+0x140`. Project1.inpx has
`emergStopDist="5" lnChgDist="200" lnChgDistIsPerLn="false"` on all 49 connectors. The offset order and these
values match, so the names below are UNPROVEN but consistent:

```
value    = min(toward.value - 5,
               FromPos - emergStopDist - 5*(lanes beyond the from-lanes - 1) - 2.5*(lane & 1))
scale    = LaneChangeDistanceScaleFactor(side, link, lane)   // 1, or the lanes to cross when per lane
dist     = fixed:  {null, FromPos - scale*lnChgDist, 1}      // +0x140 == null
           else:   {lnChgDistDistr, FromPos, scale}
dist     = toward.dist  if toward is fixed and own position > toward's (keep the more upstream one)
tie byte = lane > firstFromLane ? -1 : 1                     // the side the connector lanes are on
```

`FromPos` is `CLinkBase::GetFromLinkEndPointPosition`, the connector start on the link.
`LaneChangeDistanceScaleFactor` @0x180042b20 returns 1.0 unless `+0x138` (per lane) is set. Otherwise it returns
`lane - lastFrom + numLeftNoTo` on the left, or `firstFrom - lane + numRightNoTo` on the right.

This decodes the direction byte that `lane_change.rs` had marked UNPROVEN ("tie-break direction"). It is the
direction towards the connector lanes, with -1 = to lower lane numbers.

### 2. `Concretize` (Simulation 2025 `0x1801453b0`)

```
fixed:  pos_limit = dist.base
else:   p = (stochastic callback == 1) ? 0.5 : concretizer+0x10
        pos_limit = min(GetPositionForPercentile(p), value - 5.0)
value, direction byte copied
```

### 3. `AktSpurInfo` step (2025 `0x1801c8d70`, 2027 `FUN_180211380`)

`next` is the concretized info of the lane that the current lane continues into on the next route element.
`offset = param_5 + element[+0x18]`.

```
d = next.value - offset
if d < cur.value:                          // downstream is more restrictive
    value     = param_8 ? max(dyn, d) : d   // dyn = FUN_1801c8980 (param_8 is always 0 in WunschSpwRichtung)
    pos_limit = min(cur.pos_limit, value - (next.value - next.pos_limit))
    direction = next.direction
else: unchanged
```

So the downstream margin `value - pos_limit` (lane-change distance minus the emergency stop) moves along the route.

**Answer:** `pos_limit` is the position from which the driver wants to leave the lane. For Project1 that is
`connector start - 200 m`. `value` is the emergency stop position, which is about `connector start - 5 m`.

## Port

`lane_change.rs`: `LaneInfo` (2025 layout documented), `DistanceDistribution`,
`LaneChangePositionDistribution::{create_from_fixed_value, create_from_distance_distribution,
get_position_for_percentile}`, `LaneInformation`, `concretize`, `refine_lane_info`, `ConnectorLaneChange`,
`lane_change_distance_scale_factor`, `non_connecting_lane_info`, `DEFAULT_LN_CHG_DIST`.

Not ported (`shortcut:` or noted in the doc comment):

- the per-vehicle-class distributions (Op `0x180041b70`; Project1 has none);
- `FUN_1801c8980` (param_8 = 0 in `WunschSpwRichtung`);
- the 2027 `ComputeFixedLaneChangePosition`;
- the `+0x28` flag and `+0x2a` offset word (not read by `WunschSpwRichtung`).

### SUMO mapping

`sumo_adapters::sumo_pos_limit(length)` builds the fixed Project1 distribution with `FromPos = LaneQ::length` and
concretizes it: `pos_limit = length - 200`. `MSLCM_LC2013::vissim_w74_wants_change` now fills
`SumoLane::leave_by` with it. `best_length` stays `LaneQ::length`.

UNPROVEN: that `LaneQ::length`, measured from the lane start, stands for the connector start in the vehicle's
lane coordinate. SUMO's `bestLanes` continuation already takes the minimum along the route, which plays the role
of the `AktSpurInfo` refinement. Per-lane distances (scale > 1) are not mapped, because Project1 has none.

## Tests

- `lane_change::concretize_fixed_takes_base`: (200, 300, 1) gives base 100, and scale 2 gives -100. A fixed
  distribution never calls the stochastic callback.
- `lane_change::concretize_distribution_percentile`: uniform 0..100, base 300. Mode 1 gives 250, or 245 when
  capped by `value - 5`. p 0.9 gives 255 (capped); p 0.2 gives 220, and 140 at scale 2.
- `lane_change::refine_takes_more_restrictive_downstream`: (1000, 800) and next (400, 200), offset 150, give
  (250, 50). Own 30 is kept. A less restrictive downstream leaves it unchanged. dyn 300 gives (300, 100), and
  dyn 200 gives (250, 50). An invalid dyn or a missing lane gives `None`.
- `lane_change::scale_factor_counts_lanes_when_per_lane`: 1 when not per lane. Otherwise 2 and 1, and 3 and 3
  with the no-to lanes.
- `lane_change::non_connecting_lane_project1_defaults`: lane 1 gives value 492.5, base 300 and direction +1. A
  more upstream neighbour gives (475, 250). Lane 4 per lane gives (490, 100, -1).
- `lane_change::non_connecting_lane_with_distribution`: own is kept against 450, the neighbour is taken at 350,
  and the neighbour is never taken when it has a distribution.
- `sumo_adapters::pos_limit_is_lane_change_distance_before_lane_end`: 300 gives 100. W74 wishes left at
  100.5 m, not at 100 m.
- `sumo_core` `vissim_lane_change_answer_comes_from_w74`: the threshold moved from 300 m to 100 m.

## Re-run: hook on vs off

Setup: the same script and scenario as `lanechange_wiring_effect.md` (`lc_effect\run.py`, dense net, 3-lane
weave, 900 s, step 0.1, `vissimW74LaneChange` off/on, `w74ax` 1/2/4, seeds 1 and 2). The binary is a debug `sumo`
built from a `git archive` of HEAD 9236e14cf plus only this change. The pedestrian files in the shared worktree
were mid-edit by another agent and did not compile. **Every "off" run reproduces the earlier baseline exactly**
(1042/989/322 and 1075/1050/251 changes, with the same arrivals and speeds).

**`lc.xml` now differs between on and off for every `w74ax` and both seeds.** Before, it was byte-identical.

Lane changes per edge, off / on:

| seed | w74ax | total | WA | AW | EA | AE | :A_1 | :A_4 |
|---|---|---|---|---|---|---|---|---|
| 1 | 1.0 | 1042 / 1057 | 309 / 313 | 236 / 249 | 348 / 324 | 141 / 150 | 4 / 7 | 4 / 14 |
| 1 | 2.0 | 989 / 956 | 293 / 302 | 220 / 226 | 335 / 300 | 131 / 116 | 2 / 4 | 8 / 8 |
| 1 | 4.0 | 322 / 317 | 82 / 56 | 97 / 120 | 102 / 115 | 40 / 26 | 0 / 0 | 1 / 0 |
| 2 | 1.0 | 1075 / 1030 | 332 / 305 | 238 / 248 | 345 / 315 | 148 / 143 | 4 / 6 | 8 / 13 |
| 2 | 2.0 | 1050 / 979 | 329 / 297 | 252 / 236 | 302 / 286 | 159 / 144 | 3 / 8 | 5 / 8 |
| 2 | 4.0 | 251 / 247 | 81 / 78 | 57 / 46 | 71 / 70 | 42 / 47 | 0 / 0 | 0 / 6 |

By reason, off / on, seed 1, `w74ax` 2: strategic 36 / 5, strategic|urgent 443 / 446, speedGain|urgent 2 / 0,
cooperative|urgent 99 / 92, keepRight 361 / 363, speedGain 48 / 50. The other runs show the same signature:
non-urgent `strategic` drops to 1-9 in every on run, and `speedGain|urgent` goes to 0. W74 wishes from
`length - 200 m`, and that window starts before LC2013's urgent window (`laDist` is about 140-280 m at 13.9 m/s).
Inside it the hook answers `STRATEGIC|URGENT`, where LC2013 would have said plain `strategic` or nothing. On the
approaches WA/EA (lane length 1492.8 m), the 10th percentile of strategic change positions moves upstream, from
345 m to 306 m (seed 1, ax 2). The median is unchanged at 492.8 m.

Traffic, off / on, seed 1: arrivals 720/680, 666/638, 187/140, and mean speeds 8.28/7.86, 8.20/7.66,
5.73/6.31 m/s. Seed 2: arrivals 695/734, 661/696, 143/133. 0 collisions in all runs; ax 4 has 4 teleports both
on and off. The direction of the traffic effect depends on the seed. The lane-change signature does not.

Still a shortcut: VISSIM has no multi-lane reference here (Project1 is single-lane, 0 lane changes), so this
shows that the hook now acts. It does not show that it matches VISSIM.
