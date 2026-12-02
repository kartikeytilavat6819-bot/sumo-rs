# SUMO Lab bridge sidecar

A small Python/Tornado process that turns the Rust SUMO port into a live,
browser-controllable simulation:

1. compiles a P10 scenario document with `netconvert` (Rust port binary),
2. starts `sumo` (Rust port binary) with a TraCI server,
3. streams one Snapshot v2 message per simulation step over WebSocket,
4. accepts validated `play` / `pause` / `step` / `signal` commands,
5. serves source-linked standards results for the active scenario at `/standards`,
6. rebuilds and restarts on an edited scenario (`POST /run`) so the browser can
   edit, rerun and compare without restarting the sidecar.

`sumo_core` is untouched: everything happens through the existing TraCI server
(`--remote-port`) and the existing netconvert/sumo executables.

## Why TraCI instead of `--fcd-output`

The `--fcd-output` device is the obvious snapshot source, but its file sink is
buffered and not flushed per step (see `utils/iodevices/output_device.rs`,
`post_write_hook` only flushes cout/cerr), so a tailing reader lags or stalls.
The sidecar therefore subscribes to per-step vehicle and traffic-light variables
over TraCI and builds the same per-step floating-car payload from them. The
field mapping is the one in `crates/sumo_api/README.md`.

## Requirements

- Python 3.9+ with `tornado` (6.x).
- Built Rust binaries for `sumo` and `netconvert`. There is no official SUMO
  install dependency and no Python `traci` package dependency.

## Run

```bash
python tools/sumo_bridge/server.py \
    --scenario tools/sumo_bridge/samples/ma-intersection.json \
    --sumo /path/to/sumo \
    --netconvert /path/to/netconvert \
    --port 8765
```

Then connect to `ws://127.0.0.1:8765/ws`. `GET /health` returns the same status
payload for a readiness probe.

Options:

| Flag | Meaning |
|---|---|
| `--scenario` | P10 scenario JSON; compiled with netconvert |
| `--net-file`, `--route-file` | prebuilt network/routes, skips the compile step |
| `--sumo`, `--netconvert` | binary paths (also `$SUMO_BIN`, `$NETCONVERT_BIN`) |
| `--standards-bin` | `standards-eval` binary for `/standards` (also `$STANDARDS_EVAL_BIN`) |
| `--out-dir` | where compiled files go (default: a temp dir) |
| `--begin`, `--end`, `--step`, `--seed` | run window when no scenario is given |
| `--speed` | simulated seconds per wall-clock second while playing (default 8.0: the 10-minute sample run finishes in about 75 s) |
| `--host`, `--port` | listener (default `127.0.0.1:8765`) |

One process owns one run at a time; `POST /run` replaces it. Several browsers may
connect; they share the run and its state, so `pause` from one affects all of them.

## Protocol

Snapshots are the raw Snapshot v2 payload of `crates/sumo_api/README.md` — no
envelope — so a client identifies them by the presence of `simTimeMs`:

```json
{"schemaVersion":2,"simTimeMs":1500,
 "vehicles":[{"id":"f1.0","typeId":"passenger","x":608.0,"y":491.75,
              "angleDeg":90.0,"speedMps":14.2,"roadId":"e_m1",
              "laneId":"e_m1_0","lanePositionM":108.0,"waitingTimeS":12.5}],
 "trafficLights":[{"id":"center","phaseIndex":0,"phaseName":"","state":"GGrr"}]}
```

`waitingTimeS` is SUMO's accumulated waiting time for that vehicle
(`VAR_ACCUMULATED_WAITING_TIME`, `0x87`), in seconds with one decimal at most;
it is omitted when the value is unknown rather than sent as `0`. A v1 payload
without it still parses in the browser and simply has no waiting time to show.

Control messages are JSON objects with a `type`. Replies carry `type: "ack"` or
`type: "error"` with a stable `code`:

| Client message | Effect | Error codes |
|---|---|---|
| `{"type":"hello","schemaVersion":2}` | version handshake | `unsupported_schema_version` (client newer than 2; connection is then closed) |
| `{"type":"play"}` | step continuously at `--speed` | `run_finished` |
| `{"type":"pause"}` | stop stepping | `run_finished` |
| `{"type":"step","steps":1}` | advance N steps, stay paused | `invalid_steps`, `run_finished` |
| `{"type":"signal","signalId":"center","state":"GGrr"}` | force a traffic-light state | `invalid_signal`, `unknown_signal`, `not_ready`, `run_finished` |

A `signal` state must have exactly one character per controlled link (the length
of the last reported state for that light) and only `r y g G o O u`; anything
else is rejected instead of being sent to SUMO. The state is applied before the
next step because the TraCI socket belongs to the step thread, so it becomes
visible in the following snapshot.

`{"type":"status",...}` messages report `state` (`loading`, `running`, `paused`,
`finished`, `error`), `simTimeMs`, the run window, `speed`, a terminal `error` string,
and the run identity a results view needs: `seed` and `scenarioHash` (the SHA-256 of
the canonical scenario JSON, `null` when `--net-file` was used instead of `--scenario`).

## Run/edit loop endpoints

```bash
GET  /scenario   # {"scenario": {...}, "scenarioHash": "..."}: the active document, for editing
POST /run        # body: {"scenario": {...}} or a bare scenario document
```

`POST /run` validates the document, compiles it into
`<out-dir>/rev-<revision>-<hash12>/` (one directory per revision and content, so runs
never overwrite each other), and only then swaps runs: every connected browser gets
the new `scene` frame and a `loading` status carrying the new `scenarioHash`, the old
sumo is stopped, and the new one starts playing. Output a replaced run still
publishes while shutting down is dropped. If validation or the compile fails, the
old run keeps going untouched. The reply is `{"scenarioHash", "revision", "status"}`.

Failures: `bad_json` (400), `invalid_scenario` (400, with `issues: [{path, message}]`
in P10 `ValidationIssue` form: non-positive widths, speeds, counts or intervals,
unknown node/edge references, ids that are not `[A-Za-z0-9_.:-]+`, a bad run window
or seed), `run_in_progress` (409, a rebuild is already running), `compile_failed`
(422, netconvert's message), `compile_unavailable` (503, no `--netconvert`),
`run_failed` (500).

## Location endpoints (OpenStreetMap)

Pick a real intersection and turn it into a runnable scenario. The extract comes
from the public OSM map API (`api.openstreetmap.org/api/0.6/map`) for a small
bounding box, so no Overpass instance is needed; place search is proxied to
Nominatim so the request carries a User-Agent.

```bash
POST /location/search    # {"query": "Kendall Square, Cambridge"} -> {"results": [{label, lat, lon}]}
POST /location/survey    # {"lat", "lon", "radius_m"} -> {surveyId, junctions: [{id, name, approaches,
                         #   classes, distanceM, signals}], source: {license: "ODbL-1.0", ...}}
POST /location/scenario  # {"surveyId", "junctionId", "label"} -> {scenario, source}
```

`survey` keeps the parsed extract in memory (last 8 surveys) so choosing a
junction does not fetch it again. `scenario` builds a P10 document for that
junction: one node at the junction, one endpoint per approach clipped to 140 m,
an inbound and/or outbound edge per approach (one-way rules from the tags), lane
counts/widths/speeds from the tags, bus/cycle lanes from `busway`/`cycleway`, a
signal plan when the junction is tagged `traffic_signals`, and demand estimated
from the road class (OSM has no counts). The document compiles with the Rust
netconvert like any other scenario.

Failures: `bad_query` (400), `bad_coordinates` (400), `unknown_survey` /
`unknown_junction` (404), `too_few_approaches` / `unusable_junction` (422),
`bad_osm` (502), `osm_unavailable` / `geocoder_unavailable` (503).

The browser shows the attribution `© OpenStreetMap contributors (ODbL)` and the
source note, and nothing claims the model is a survey.

## Standards endpoint

The rule engine is Rust (`crates/standards_adapter`); the bridge owns no rules.
It runs the `standards-eval` binary and passes the JSON report through.

```bash
GET  /standards           # the scenario this run was started from (--scenario)
POST /standards           # body: {"scenario": {...}} or a bare scenario document
```

The report (`schemaVersion` 1) has headline counts — `evaluated` (passed +
error), `warning`, `exception`, `notApplicable`, `notEvaluated` — never merged
into a score, and per rule: `ruleId`, `title`, `requirement`, `outcome`
(`pass` / `error` / `warning` / `exception` / `not_applicable` /
`not_evaluated`), `severity`, `section`, `locator`, `applicability`, `inputs`
(the scenario field paths and values the rule read), `detail`, and the cited
`source` (publisher, title, edition, revision, url).

```bash
python tools/sumo_bridge/server.py --scenario data/scenarios/sample-ma-intersection.json \
    --sumo /path/to/sumo --netconvert /path/to/netconvert \
    --standards-bin /path/to/standards-eval
```

Build that binary with `cargo build --release -p standards_adapter`; it is
`target/release/standards-eval` (`standards_eval.exe` on Windows) and reads a
scenario from `--scenario <file>` or stdin.

Failures are JSON errors with a stable code: `bad_json` (400),
`invalid_scenario` (400), `unsupported_schema_version` (400),
`no_active_scenario` (409, no `--scenario` and no body), `standards_unavailable`
(503, no binary), `standards_timeout` (504). A missing evaluator is reported,
never silently treated as "no results". The endpoint sets
`Access-Control-Allow-Origin: *` so the Vite dev server or a `file://` page can
read it.

## What the compiler emits

`scenario.py` writes `nodes.nod.xml`, `edges.edg.xml` and `routes.rou.xml`, then
runs netconvert. Compiled:

- nodes and their positions (`x`, `y`, optional `z`);
- edges: from/to, lane count, per-lane width, speed limit; lane `use` `bus` and
  `bicycle` become `allow="bus"` / `allow="bicycle"`;
- demand flows as `<flow from to number begin end>` with one `vType` per
  `vehicle_type`, written in departure order (sumo drops an entry that departs
  before the previous one, which silently removed the sample's bus flow); sumo
  routes them at insertion (`VEHPARS_FORCE_REROUTE`);
- a node named by a signal plan becomes `type="traffic_light"`, so netconvert
  builds a program for it.

Not compiled, and why:

- **signal phase durations/movements** — mapping `from_edge`/`to_edge`/`turn`
  to SUMO link indices is the unbuilt scenario→SUMO compiler (MVP spec G5).
  netconvert's generated program is the baseline; runtime control uses
  `setRedYellowGreenState`.
- **lane `direction`** and `parking` use — needs bidirectional edge modelling,
  which changes lane topology beyond the MVP.
- **transit stops/lines, median, sidewalk, curb** — no SUMO counterpart yet.

## Tests

```bash
python -m unittest discover -s tools/sumo_bridge/tests
```

110 tests, stdlib `unittest` (+ tornado's test case) only. They cover the generated XML, the canonical
scenario hash, the TraCI wire framing and value decoding, the snapshot contract,
the status payload (including `seed` and `scenarioHash`), every command
rejection, the `/standards` endpoint (report passthrough, failure codes,
HTTP contract), scenario validation, and `/scenario` + `/run` (rebuild, session
swap, dropped output of the replaced run, every failure code).

The end-to-end test (compile the sample, run sumo, step, assert vehicles and a
signal state) is skipped unless binaries are provided:

```bash
SUMO_BIN=/path/to/sumo NETCONVERT_BIN=/path/to/netconvert \
  python -m unittest discover -s tools/sumo_bridge/tests
```

It was last run against the Rust port binaries and streamed a 20-link signal
state and 35 vehicles per step from the bundled sample.

## Limits

- One run at a time; `POST /run` stops the current one. There is no cancel yet.
- A rebuilt run starts playing at once at `--speed`; the bridge's own first run
  (from `--scenario`) waits paused until a client plays it or POSTs `/run`.
- `--speed` pacing uses wall-clock sleeps; a slow machine simply steps slower.
- Newly departed vehicles appear from the step after they are first seen
  (discovery is a per-step id-list query, not a full-net context subscription).
- No authentication and no TLS: bind to `127.0.0.1` (the default) unless the
  network is trusted.
- Snapshots are schema v2: v1 plus `waitingTimeS` per vehicle (MVP gap G6). The
  status frame keeps its own `schemaVersion` 1.
