# MVP spec gaps — status

Tracks the ten gaps in `MVP_SPEC.md` section 11 against the code that exists today.
Update this file when a gap closes; the spec itself stays the contract.

| Gap | Need | Status | Evidence / note |
|---|---|---|---|
| G1 | Bike facility class (painted/buffered/separated) + buffer width in `Lane` | **closed** | `Lane.facility` + `Lane.buffer_width_m` in `crates/scenario`; OSM maps `cycleway:*` and its buffer; the panel edits it; a buffered lane compiles to the bicycle lane width including the buffer |
| G2 | Median type/width, sidewalk presence/width, curb presence/height in the cross-section | **closed** | `road.cross_section` (median, sidewalk, curb) in the model and panel; design data the compiler does not simulate, said so at the mapping |
| G3 | Signal conflict validation (duplicate green, conflicting greens, coverage) | **closed** | `validation.rs` + `scenario.py`: duplicate green, conflicting greens, uncovered movements, phase sanity; OSM's generated plans still pass |
| G4 | Scheduled transit headway | **open** | `TransitLine` has no headway; stops and lines are not compiled to SUMO |
| G5 | Scenario → SUMO compiler (network, routes, types, signals, detectors) | **closed** | `tools/sumo_bridge/scenario.py` + Rust netconvert; detectors are not in the MVP screen set |
| G6 | Per-vehicle waiting time (+ snapshot version bump) | **closed** | Snapshot v2 adds `waitingTimeS`; v1 payloads still render; queue overlay counts creeping queues |
| G7 | Versioned results document with deterministic ordering | **closed** | `RESULTS_SCHEMA_VERSION`, ordered metric rows, sorted bins/signals, unlike runs refused |
| G8 | Scenario → evaluation-context mapping + field lint | **open** | Context derivation exists; the lint that every rule path resolves does not |
| G9 | Rule profiles covering the section-8 categories | **open** | Massachusetts catalogs exist; coverage for the G1/G2 fields and other categories is thin (2 rules evaluate on a real junction of 211) |
| G10 | Web shell on real scenario/bridge/results | **closed** | The app runs the bridge, edits, rebuilds, compares; no mock path remains |

## Order of work

1. ~~Wave 1: G1+G2, G3, G6~~ — merged (`be880de15`, `00ae5dcce`, `c8c1e4961`).
2. Wave 2: G4, G8, G9.
3. Closed gaps keep their tests green; any regression reopens them.
