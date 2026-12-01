# Product path tests

Integration tests for the MVP product path, run against the real Rust binaries:

```
fixtures/intersection.osm --netconvert--> net.xml --sumo--> tripinfo/fcd/statistic
                                                              |
                                                              +--> Snapshot v1 frame --> web/
```

They are Python `unittest` (stdlib only), like `tools/oracle/` and `tests/run_tests.py`.
The SUMO core is not modified and no golden `.net.xml` is stored, so a change in
formatting or in an unrelated tool cannot fail these tests.

| Test | Contract |
|---|---|
| `test_netconvert_fixture.py` | A synthetic MA four-way OSM intersection imports to a signalized network: 8 external edges, 2 lanes per direction, one 4-phase static program; same input builds the same net. |
| `test_deterministic_run.py` | Same run identity (net, routes, seed, end) reproduces tripinfo/fcd exactly and the statistic document apart from wall-clock `<performance>`; a different seed changes a metric beyond floating-point noise (MVP A4/A5). |
| `test_fcd_snapshot_contract.py` | Every FCD step maps onto Snapshot v1 (`schemaVersion`, `simTimeMs`, `vehicles[]`, `trafficLights[]`): unique ids, SI units, `roadId`/`laneId`, `lanePositionM` inside the lane, one signal symbol per link. Empty steps stay valid. |
| `test_frontend_frame_contract.py` | The frame fills the browser model in `web/src/types.ts` (`SignalColor`, `SignalState`, `VehiclePose`) and its `schemaVersion` equals `SNAPSHOT_SCHEMA_VERSION` in `crates/sumo_api`. |
| `test_standards_report_contract.py` | The standards report seam: `REPORT_SCHEMA_VERSION` in `crates/standards_adapter` equals the browser and bridge constants, the browser accepts exactly the rule engine's six outcomes, and the headline count fields match between Rust and `web/src/lib/standards.ts`. |

## Run

```sh
cargo build -p sumo -p netconvert          # debug binaries land in target/debug
python -m unittest discover -s tests/product -t tests/product -v
```

Outside CI, point the tests at binaries built elsewhere (a shared
`CARGO_TARGET_DIR` in a worktree):

```sh
SUMO_BIN=/c/Users/me/sumo-rs-target/debug/sumo.exe \
NETCONVERT_BIN=/c/Users/me/sumo-rs-target/debug/netconvert.exe \
python -m unittest discover -s tests/product -t tests/product -v
```

`SUMO_HOME` is not required: the Rust tools fall back to their built-in type maps.

## Not covered (on purpose)

- Values are compared to this build's own earlier run, not to C++ SUMO. The
  fidelity gate (`tools/oracle`, `tests/run_tests.py`) stays authoritative.
- No committed golden net/FCD: output formatting and float text are not stable
  across platforms, and the MVP spec does not claim cross-platform bit identity.
- No TraCI/WebSocket transport, no browser build: `web/` is covered by its own
  `npm test`; this seam is the JSON frame only.
- The standards seam is checked as text (constants, outcome names, count fields).
  Running `standards-eval` needs a cargo build, so the bridge's subprocess path
  is covered by `tools/sumo_bridge/tests` with a stand-in evaluator.
- No per-vehicle `waitingTimeS` (MVP gap G6): the frame is v1 until the bridge
  bumps `SNAPSHOT_SCHEMA_VERSION`.
