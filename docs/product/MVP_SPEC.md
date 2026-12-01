# SUMO Lab MVP and UX specification (P01)

Scope: a browser-based 3D traffic-planning lab over the existing Rust SUMO port.
Product features never change default SUMO behaviour; the SUMO fidelity gate stays authoritative.

This document defines product behaviour and the contracts other workstreams must satisfy.
Field-level schemas remain owned by P02 (`standards`) and P10 (`scenario`). Where the
current sibling artifacts cannot express an MVP requirement, section 12 lists the gap and
an owner instead of inventing a parallel model here.

## 1. MVP scope

**In:** one Massachusetts signalized intersection and its approach links that can be loaded,
edited (cross-section, demand, signal timing, transit stop/line), simulated with a fixed seed,
viewed in 3D, compared against a preserved baseline, and replayed deterministically. The UI
shows traffic metrics and source-linked standards results.

**Out of MVP (named so nobody builds them by accident):**
- Networks larger than one intersection and its approach links; multi-intersection corridors.
- Import of arbitrary `.net.xml`, OSM, or VISSIM files. MVP input is the P10 scenario document
  plus one bundled sample; conversion tooling is deferred.
- Other states. The rule system stays extensible; only federal MUTCD 11th Ed. Rev 1,
  Massachusetts amendments, and the public MassDOT/MBTA rules in the MVP profiles ship.
- Adaptive/actuated signal control and transit signal priority (P10 v1 has fixed-time plans only).
- Pedestrian/micro-mobility simulation beyond what SUMO already models; crash/safety prediction.
- Emissions, noise, and fuel metrics.
- Multi-user collaboration, accounts, cloud storage, server-side persistence (local files only).
- Any claim of full standards compliance (see 8).

## 2. Users and constraints

- **Planner/engineer** (primary): tests lane, signal, bus and bike changes and needs defensible numbers.
- **Reviewer** (secondary): opens a scenario file the planner sent, reads the comparison and cited rule results.
- A "shared" scenario is a JSON file the planner sends; there is no account or server.

Runtime constraints:
- Chromium/Firefox/Safari with WebGL2 (P09's Three.js renderer requirement). Without WebGL2 the
  app shows a message and keeps the 2D/table UI usable.
- Frontend: P08 `web/` (Vite + TypeScript + React + Three.js), Node.js 22.12+.
- All data stays in the browser and in user-chosen local files. No telemetry, no remote API calls
  at runtime; citation links open the public source in a new tab only when clicked.

## 3. User flows

1. **Load**: open a scenario JSON file (or the bundled sample MA intersection). Revision 1 becomes the
   read-only baseline.
2. **Inspect cross-section**: click an approach -> lanes, widths, median, bike/bus facilities, curbs and
   sidewalks in a 2D strip plus the 3D view.
3. **Edit geometry**: change lane count/width, add or remove a bus lane or bike lane, set the bike
   facility class (painted, buffered, separated), median, sidewalk/curb; mark the scenario modified.
4. **Edit demand**: per origin/destination movement volumes by time window; vehicle-type mix
   (passenger, truck, bus, bicycle).
5. **Edit signal**: phases, green/yellow/all-red durations, offset; cycle is derived and displayed.
   Bus priority is not in MVP.
6. **Edit transit**: bus line route, stop location/length, dwell time, scheduled headway.
7. **Run**: fixed seed -> progress -> results. Same scenario + seed produces identical results on the
   same build.
8. **Watch**: 3D playback of the recorded run with play/pause/scrub and speed; click a vehicle for its
   state at that step; queue and signal overlays.
9. **Compare**: select baseline vs experiment -> signed metric deltas with units, charts, geometry/signal diff.
10. **Check standards**: run rule profiles -> results grouped by outcome, each with citation; click to
    highlight the element in 3D.
11. **Save/export**: scenario JSON, experiment JSON, results summary (JSON + CSV), standards report.

## 4. Screen inventory

| # | Screen | Purpose | Key elements |
|---|---|---|---|
| S1 | Start | Load sample or file, reopen recent local scenarios | file picker, sample list, recent list |
| S2 | Workspace shell | Frame for all views | 3D viewport, left tool panel, right inspector, bottom timeline/results tabs |
| S3 | Cross-section editor | Edit one approach | lane strip, add/remove lane, lane use, bike facility class, median, sidewalk/curb, width fields |
| S4 | Demand editor | Volumes and mix | table by movement x time window, vehicle-type mix |
| S5 | Signal editor | Fixed-time phasing | phase timeline, timing fields, derived cycle, validation messages |
| S6 | Transit editor | Bus operations | route, stop placement/length, dwell, scheduled headway |
| S7 | Run panel | Start/stop a run | seed, duration, run button, progress, run id and scenario hash |
| S8 | Playback | Watch the recorded run | timeline scrubber, speed, camera presets, queue/signal overlays |
| S9 | Metrics dashboard | Queues, delay, throughput, bus reliability | per-approach/movement tables, time series, conflict counts |
| S10 | Compare | Baseline vs experiment | delta table, overlaid time series, structural diff list |
| S11 | Standards results | Source-linked checks | outcome groups, per-result citation drawer, severity filter |
| S12 | Export/report | Share outputs | export buttons, report preview (printable HTML) |

## 5. Scenario model contract (P10)

MVP edits are expressed only through `crates/scenario` documents; the UI never edits SUMO XML directly.
P10 must provide the following semantics (names are P10's choice; `schema_version` and field paths are P10's):

- `Scenario`: id, revision, name, road, demand, signals, transit, simulation(seed, begin/end/step).
- `Lane`: id, use (general/bus/bicycle/parking), direction, width. **Gap G1:** bike facility class
  (painted/buffered/separated) and buffer width.
- Cross-section context: **Gap G2:** median type/width, sidewalk presence/width, curb presence/height.
- `DemandFlow`: origin/destination edge, vehicle type, count, start, departure interval (time windows are
  multiple flows). No gap.
- `SignalPlan`/`SignalPhase`/`SignalMovement`: fixed-time phases, indications, offset, derived cycle.
  **Required validation (G3):** a movement may not receive a green indication in two phases of one plan,
  and two conflicting movements may not both be green in the same phase; the phase set must cover each
  controlled movement. The current validator checks structure but not these conflicts.
- `TransitLine`/`TransitStop`/`TransitStopVisit`: route, stop extent, dwell. **Gap G4:** scheduled headway
  (needed for bus reliability).
- Experiments reference `(scenario_id, revision)`; validation rejects a candidate equal to its baseline.
- Every rejection surfaces `path` + `message` to the UI unchanged (P10 `ValidationIssue`).

## 6. Simulation bridge contract (P11)

The bridge (`crates/sumo_api`) owns the browser-facing protocol; transport (WebSocket/SSE/polling) is out
of scope for this spec. It must provide:

- **Compile**: scenario document -> SUMO network, routes, vehicle types, fixed-time signals, detectors/loops
  needed for section 9. This compiler is currently unassigned (G5); propose P11.
- **Run**: request with scenario document/revision, seed, begin/end/step, requested outputs; response with
  run id, progress (sim time, departed/arrived counts), cancellation, and terminal error with code/message.
- **Snapshots**: `Snapshot` v1 (`schemaVersion`, `simTimeMs`, `vehicles[]`, `trafficLights[]`) is the step
  stream. **Gap G6:** per-vehicle `waitingTimeS` (queue overlay and vehicle inspector) — add without breaking v1
  by bumping `SNAPSHOT_SCHEMA_VERSION`; clients reject unknown newer versions.
- **Results**: a versioned results document (G7) with run id, scenario hash, seed, simulator/bridge versions,
  metric rows, conflict events, and export-ready ordering (section 10). Results are computed from SUMO outputs
  (tripinfo, lane-area/induction-loop detectors, SSM), not from UI approximations.
- **Playback**: the UI replays recorded snapshots; it does not re-simulate during scrub (A10).

## 7. Metrics definitions (MVP)

Each metric is grouped by approach and, where meaningful, by movement and vehicle type. Bins default to
15 min. Each metric row carries direction, unit, sample size, seed, and scenario hash.

- **Queue length**: vehicles halting upstream of the stop line, from lane-area detectors or the TraCI halting
  count (`lane.getLastStepHaltingNumber`). Report max and mean per bin; unit: vehicles (and metres of queue
  when a lane-area detector gives it). Source: MSLaneAreaDetector / TraCI lane API.
- **Delay**: mean time loss per vehicle from `tripinfo.timeLoss`; unit: s/veh. Also report total delay (veh·s).
- **Throughput**: vehicles completing each movement per hour from induction loops / edge data; unit: veh/h.
- **Bus reliability**: observed vs scheduled headway (mean, standard deviation, max) per stop; mean bus
  stop-to-stop travel time; mean dwell time. Unit: s. Requires G4.
- **Conflicts**: count of SSM surrogate-safety events by type, severity and location; TTC/PET thresholds are
  displayed next to every count. Source: `ms_device_ssm`.

No metric is shown without its seed, scenario hash, simulator version, and time bin. Missing data is shown
as "not available", never as zero.

## 8. Standards results presentation (hard rules)

- Results map one-to-one to the P02 `RuleOutcome` values: `passed`, `violation`, `warning`, `exception`,
  `not_applicable`, `not_evaluated`. Manual checks and undecidable predicates are never compliance.
- Headline counts, never merged into a score: **evaluated** (passed + violation, both shown), **warning**,
  **exception**, **not evaluated** (not_applicable + not_evaluated, with the two sub-counts visible).
- Every result shows: rule id, title, requirement summary, source (publisher/title), edition/revision,
  section, applicability, severity, inputs used (field paths and values), outcome.
- Header text: "N rules evaluated, M not evaluated. Not a compliance determination."
- No "compliant" badge, green checkmark, letter grade, or overall score anywhere.
- No AASHTO publication text. Sources are public MassDOT/FHWA/MBTA documents or authorized
  human-authored rule tables, rendered as summaries plus citations.
- **Gap G8:** a versioned scenario -> evaluation-context mapping (field paths used by P02 predicates) must
  exist with a lint that every rule field resolves in the context schema. Owner: P02 or P10.
- Rule profiles shipping in MVP must cover at least: travel-lane and shoulder widths, intersection
  geometry/clearance, signal timing (MUTCD), bus stop placement/length/accessibility, and bike-lane
  width/separation. Coverage is whatever P03-P07 deliver; unsupported categories appear as not evaluated.

## 9. Determinism, baseline and run identity

- **Scenario hash**: SHA-256 hex over canonical JSON (UTF-8, object keys sorted, numbers in serde_json
  shortest round-trip form, arrays in authored order). The hash covers the scenario document only.
- **Run identity**: `(scenario_hash, seed, begin_s, end_s, step_s, simulator_version, bridge_version,
  results_schema_version)`. Every results view and export shows this identity.
- Baseline: loading a scenario stores `(scenario_id, revision)` immutably. Edits create a new revision;
  the baseline revision is never mutated. "Reset to baseline" reopens the baseline revision as a new revision.
- Experiments store fixed baseline and candidate references, so later edits cannot retarget them.
- Re-running the same run identity on the same build and machine must produce a byte-identical results
  summary. Cross-platform bit-identity is not claimed.
- Result rows are sorted by stable keys (approach id, movement id, bin start, vehicle type); JSON is written
  with canonical ordering. A4 verification compares the serialized document, not rendered tables.

## 10. Acceptance criteria (MVP)

| ID | Criterion | How verified |
|---|---|---|
| A1 | Bundled sample MA intersection loads, validates, and renders 3D with correct lane count/width per approach | manual + snapshot test of geometry |
| A2 | Editing lane width/use or cross-section component updates 2D and 3D and marks the scenario modified | UI test |
| A3 | Invalid input is rejected with the P10 `path: message` and never reaches the simulator: negative/zero volume or width, zero/negative phase duration, offset >= cycle, movement green in two phases, conflicting movements green together | P10 unit tests + UI test |
| A4 | Two runs with the same run identity produce byte-identical results summaries | automated replay test |
| A5 | Changing the seed changes at least one metric beyond floating-point noise | automated test |
| A6 | The baseline revision is unchanged after any edit, experiment, or run | P10 store test |
| A7 | Compare shows signed deltas with units for every metric in section 7; missing values are not zero | UI test |
| A8 | Standards panel shows the six outcomes and headline counts, and every result has source, edition, section, inputs | UI test + rule-data lint |
| A9 | No UI text or badge claims compliance or shows a score | text lint / review |
| A10 | Playback state equals the recorded snapshot for that step; no re-simulation on scrub | bridge replay test |
| A11 | A scenario with no product edits reproduces stock SUMO output unchanged | existing SUMO oracle gate |
| A12 | `cd web && npm ci && npm run build` succeeds and is the only documented frontend build command | CI/build check |
| A13 | Bridge rejects a snapshot/results schema version newer than it supports, with a clear message | bridge unit test |
| A14 | Every rule field path used by MVP profiles resolves in the evaluation context (G8) | lint in P02/P10 tests |
| A15 | A run with a missing WebGL2 context keeps tables, export, and standards usable | UI test |
| A16 | Bundled sample has provenance and licence recorded; no third-party standards text is committed | data review |

Targets (not gates until measured): 1 h simulated at 1 s steps completes in < 60 s on a 4-core dev laptop;
3D playback >= 30 fps for <= 200 vehicles.

## 11. Dependencies and gaps

| Gap | Need | Owner |
|---|---|---|
| G1 | Bike facility class + buffer width in `Lane` | P10 |
| G2 | Median, sidewalk, curb in the cross-section model | P10 |
| G3 | Signal conflict validation (duplicate green, conflicting greens, coverage) | P10 |
| G4 | Scheduled transit headway | P10 |
| G5 | Scenario -> SUMO model compiler (network, routes, types, signals, detectors) | unassigned; propose P11 |
| G6 | Snapshot vehicle waiting time (+ version bump) | P11 |
| G7 | Versioned results document with deterministic ordering | P11 |
| G8 | Scenario -> standards evaluation-context mapping + field lint | P02/P10 |
| G9 | MVP rule profiles covering the categories in section 8 | P03-P07 |
| G10 | `web/` shell integrated with real scenario/bridge/results instead of mock data | P08 |

P02/P03-P07 standards engine and data; P08/P09 frontend and 3D; P10 scenario schema; P11 bridge.
This spec defines what they must satisfy; field-level schemas are theirs.

## 12. Open questions

- Which sample intersection ships (needs public-data provenance and licence check; otherwise author a
  synthetic Massachusetts-style intersection and label it as such).
- Surrogate-safety thresholds and SSM event severity mapping (TTC default to be confirmed with a domain
  reviewer; must be visible in the UI).
- Whether the scenario->SUMO compiler (G5) lives in P11 or gets its own crate.
- Whether bus signal priority enters a later milestone (blocked on P10 signal-model support).
