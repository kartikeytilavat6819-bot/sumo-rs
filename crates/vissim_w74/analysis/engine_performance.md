# Engine performance: W74 step on a dense network

Measured 2026-12-01 on the shared 16 GB Windows dev machine while other agents were
building. Treat the figures as approximate: two debug runs of the same 2000-vehicle case
gave 23.5x and 18.0x real time.

## Build mode

The shared target dir (`C:\Users\karti\sumo-rs-target`) has **no release build**, so the
headline numbers are **debug** (`dev` profile, unoptimized). A release build of the
harness alone (in its own temp target dir) is added as a second column, so the real-time
question can be answered too.

## Harness

`C:\Users\karti\AppData\Local\Temp\opencode\perf\` (not in the repo). It is a standalone
crate with a path dependency on `vissim_w74`. Run it as `w74_perf <vehicles> <sim_s> [dt]`,
or `w74_perf micro` for the per-call timings.

- Network: a 3-lane ring at ~83 veh/km/lane, which is heavy, near-capacity traffic. The
  ring is 2.0 km for 500 vehicles and 8.0 km for 2000. A crossing conflict area sits every
  250 m. Vehicles within 80 m of a conflict area evaluate it.
- 300 s of simulated time at dt = 0.1 s (3000 steps).
- Each step calls what `sumo_adapters::decide_sumo_step` calls, split into separately timed
  loops:
  - **car-following**: `decide(Request::Longitudinal(step_inputs(..)))`. It uses the SUMO
    state mapping from `mscf_model_wiedemann::vissim_sumo_input`. The 2 m one-step guard
    with `controller::acceleration` comes from `follow_speed`. The slot-13 fallback is
    `controller::acceleration`.
  - **lane change**: `lane_flags` + `wunsch_input` + `decide(Request::LaneChange)`, then
    `winner_alc_gap_accept` using the neighbours in the target lane. Each vehicle's target
    lane is re-drawn every 30–90 s.
  - **conflicts**: `conflict_markers` (2 foe links × 3 approaching vehicles) +
    `decide(Request::Priority)` + `decide_conflict`. The crossing state cycles through
    S0/S3/S4, and S3 sometimes has a blocking vehicle. A vehicle that is not allowed to
    proceed stops at the area.
  - **bookkeeping**: sorting each lane by position (to find leaders and neighbours).
  - **integrate**: position and speed update.
- Timing uses `Instant` around each phase loop, not around each call, so the timer itself
  adds little.

## Results

| vehicles | mode | wall s | real-time factor | vehicle-steps/s | vehicle-sim-s / wall-s |
|---|---|---|---|---|---|
| 500 | debug | 3.09 | **97x** | 485 k | 48 k |
| 2000 | debug | 12.8 (16.7 on rerun) | **23.5x** (18.0x) | 470 k (359 k) | 47 k (36 k) |
| 500 | release | 0.71 | 425x | 2.12 M | 212 k |
| 2000 | release | 3.50 | 86x | 1.72 M | 172 k |

Cost per vehicle-step is flat between 500 and 2000 vehicles, so the cost grows linearly
with vehicle count. The per-lane sort is O(n log n), but it is not visible at these sizes.

### Where time goes (2000 vehicles)

| phase | debug | release | cost per unit (debug / release) |
|---|---|---|---|
| bookkeeping (lane sort) | 20.6 % | 7.4 % | — |
| car-following | 18.1 % | 14.6 % | 0.39 / 0.085 µs per call |
| lane change | 31.0 % | 30.2 % | 0.66 / 0.18 µs per vehicle-step |
| conflicts | 28.3 % | 43.0 % | 1.63 / 0.68 µs per evaluating vehicle |
| integrate | 2.0 % | 4.7 % | — |

Only 37 % of vehicle-steps evaluate a conflict area (2.22 M calls out of 6 M vehicle-steps).
Even so, conflicts are the largest phase in release.

### Per-call micro timings (`w74_perf micro`, 1 M calls each)

| call | debug µs | release µs |
|---|---|---|
| longitudinal `decide`, slot-13 fallback path | 0.32–0.41 | 0.05–0.08 |
| longitudinal `decide`, slot-13 translated path (Candidate) | 0.35 | 0.09 |
| `controller::acceleration` alone | 0.03 | 0.016 |
| lane-change wish (`lane_flags` Vec + `wunsch_spw_richtung`) | 0.51 | 0.17 |
| `winner_alc_gap_accept` | 0.06 | 0.011 |
| priority: build foes + `conflict_markers` (allocation only) | 0.85 | 0.38 |
| priority: the same + `handle_priority_tree` | 1.22 | 0.33 |
| `decide_conflict` S0 (free) / S4 (blocked) | 0.14 / 0.14 | 0.04 / 0.05 |
| `decide_conflict` S3, no blocker (1 diagnostic `String`) | 0.37 | 0.25 |
| `decide_conflict` S3 with blocker (`format!` ×2) | 0.63 | 0.34 |

## Bottleneck

The translated W74 formulas are cheap: slot 13 plus the clamp costs under 0.1 µs in
release. **The time goes into heap allocation around them**:

1. **Conflicts.** `conflict_markers` builds a `Vec<ConflictMarker>` with a nested
   `Vec<MarkerItem>` on every call. `decide_sumo_step` creates a new `Vec<String>` for
   diagnostics on every call. The S3 handlers `format!` a message string every time, so S3
   costs about 6x what S0/S4 cost. Building the markers costs as much as evaluating the
   priority tree.
2. **Lane change.** `lane_flags` allocates a `Vec<LaneFlags>` per vehicle per step. That
   allocation is most of the 0.17 µs wish cost. The wish logic and gap acceptance are
   about 0.01–0.02 µs.
3. **Debug only.** The per-lane sort (harness bookkeeping) costs about 20 %. That would
   live in SUMO's lane structures in a real integration.

## Comparison with VISSIM (stated assumption, not measured)

No VISSIM run was timed here. **Assumption:** on a desktop CPU, a dense VISSIM 2027
network runs at roughly 2–10x real time with 1000–2000 simultaneous vehicles at
10 steps/s. That is on the order of 10⁵ vehicle-steps/s per core, including VISSIM's
network, routing and output work.

On that assumption, even the **debug** engine core (about 3.6–4.8 × 10⁵ vehicle-steps/s) is
at or above VISSIM-level throughput. Release is about 17–21x higher. At dt = 0.1 s, the
engine core alone would drop to real time at about **36 k–48 k vehicles in debug** and
about **170 k–210 k in release**. At VISSIM's 20 steps/s resolution, those limits halve.

## Paths flagged for real-time risk

- **No path measured here fails real time** at 500 or 2000 vehicles, in debug or release.
- **Conflict evaluation scales with the number of approaching vehicles × foes.** Marker and
  diagnostic allocation grows with foe-link count. Large intersections with many foe links
  and long foe queues, in debug, are the first place to approach real time. A rough
  estimate: 10 foe links × 10 approaching vehicles is about 10x the marker cost measured
  here.
- **Debug builds of a full SUMO run.** This harness measures the engine core only. SUMO's
  `MSVehicle`/`MSLane` work per step (leader search, link approach, output) is not
  included. In debug it will likely dominate before the W74 code does.
- **Slot-13 coverage.** 75 % of the longitudinal calls (4.47 M of 6 M) took the
  `Unsupported` → fallback path. Only stopped or slow leaders reached the translated
  Candidate path. The timings therefore mostly measure the fallback route. The translated
  path costs about the same (0.09 vs 0.05–0.08 µs in release).

## Caveats

- The harness keeps one network-level simplification: lane changes are instant lateral
  moves with a 2 m geometric guard. It counted 736 (500 vehicles) and 3447 (2000 vehicles)
  vehicle-steps with a negative leader gap. Traffic ended jammed, with a mean speed of
  2.6 m/s, because of the density and the conflict stops. So the run measures stop-and-go
  conditions. These overlaps are not investigated here. They do not change the cost per call.
- Priority results are computed but do not affect movement. Only the conflict-area flag
  stops vehicles.
- The runs are single-threaded, and other agents were loading the machine at the same time.
