# MVP spec gaps — status

Tracks the ten gaps in `MVP_SPEC.md` section 11 against the code that exists today.
Update this file when a gap closes; the spec itself stays the contract.

| Gap | Need | Status | Evidence / note |
|---|---|---|---|
| G1 | Bike facility class (painted/buffered/separated) + buffer width in `Lane` | in progress | Agent `g1g2-crosssection` adds the fields, the SUMO mapping and the panel controls |
| G2 | Median type/width, sidewalk presence/width, curb presence/height in the cross-section | in progress | Same agent; design data that the simulated network does not model, said so in the compiler |
| G3 | Signal conflict validation (duplicate green, conflicting greens, coverage) | in progress | Agent `g3-signals`; rules in the Rust model and the bridge validator |
| G4 | Scheduled transit headway | planned | Needs `TransitLine.headway_s` and compiling stops/lines to SUMO bus flows |
| G5 | Scenario → SUMO compiler (network, routes, types, signals, detectors) | **closed** | `tools/sumo_bridge/scenario.py` writes node/edge/route files, calls netconvert, maps lanes, flows, signal nodes; the Rust `netconvert` builds the network. Detectors are not part of the MVP screen set |
| G6 | Per-vehicle waiting time (+ snapshot version bump) | in progress | Agent `g6-waiting`; snapshot v2, queue overlay, old payloads still render |
| G7 | Versioned results document with deterministic ordering | **closed** | `web/src/lib/results.ts`: `RESULTS_SCHEMA_VERSION`, metric rows ordered by `RESULT_METRICS`, bins and signals sorted; `compareResults` refuses unlike runs |
| G8 | Scenario → evaluation-context mapping + field lint | planned | Context exists (`crates/standards_adapter/src/context.rs`); the lint that every rule path resolves is the missing half |
| G9 | Rule profiles covering the section-8 categories | partial | Massachusetts design/MUTCD/bike/streetscape/MBTA catalogs shipped; coverage for the new G1/G2 fields and other states is open |
| G10 | Web shell on real scenario/bridge/results | **closed** | The app runs the bridge, edits the scenario, rebuilds, compares; no mock data path remains |

## Order of work

1. Wave 1 (running): G1+G2, G3, G6.
2. Wave 2 (after wave 1 merges): G4, G8, G9.
3. Closed gaps keep their tests green; any regression reopens them.
