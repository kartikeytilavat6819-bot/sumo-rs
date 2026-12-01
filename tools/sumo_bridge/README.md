# SUMO Lab bridge sidecar

A small Python/Tornado process that turns the Rust SUMO port into a live,
browser-controllable simulation:

1. compiles a P10 scenario document with `netconvert` (Rust port binary),
2. starts `sumo` (Rust port binary) with a TraCI server,
3. streams one Snapshot v1 message per simulation step over WebSocket,
4. accepts validated `play` / `pause` / `step` / `signal` commands,
5. serves source-linked standards results for the active scenario at `/standards`.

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
| `--speed` | simulated seconds per wall-clock second while playing (default 1.0) |
| `--host`, `--port` | listener (default `127.0.0.1:8765`) |

One process owns one run. Several browsers may connect; they share the run and
its state, so `pause` from one affects all of them.

## Protocol

Snapshots are the raw Snapshot v1 payload of `crates/sumo_api/README.md` — no
envelope — so a client identifies them by the presence of `simTimeMs`:

```json
{"schemaVersion":1,"simTimeMs":1500,
 "vehicles":[{"id":"f1.0","typeId":"passenger","x":608.0,"y":491.75,
              "angleDeg":90.0,"speedMps":14.2,"roadId":"e_m1",
              "laneId":"e_m1_0","lanePositionM":108.0}],
 "trafficLights":[{"id":"center","phaseIndex":0,"phaseName":"","state":"GGrr"}]}
```

Control messages are JSON objects with a `type`. Replies carry `type: "ack"` or
`type: "error"` with a stable `code`:

| Client message | Effect | Error codes |
|---|---|---|
| `{"type":"hello","schemaVersion":1}` | version handshake | `unsupported_schema_version` (client newer than 1; connection is then closed) |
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
- edges: from/to, lane count, per-lane width, speed limit;
- demand flows as `<flow from to number begin end>` with one `vType` per
  `vehicle_type`; sumo routes them at insertion (`VEHPARS_FORCE_REROUTE`);
- a node named by a signal plan becomes `type="traffic_light"`, so netconvert
  builds a program for it.

Not compiled, and why:

- **signal phase durations/movements** — mapping `from_edge`/`to_edge`/`turn`
  to SUMO link indices is the unbuilt scenario→SUMO compiler (MVP spec G5).
  netconvert's generated program is the baseline; runtime control uses
  `setRedYellowGreenState`.
- **lane `use` and `direction`** — needs `allow`/`disallow` and bidirectional
  edge modelling, which changes lane topology beyond the MVP.
- **transit stops/lines, median, sidewalk, curb** — no SUMO counterpart yet.

## Tests

```bash
python -m unittest discover -s tools/sumo_bridge/tests
```

46 tests, stdlib `unittest` only. They cover the generated XML, the canonical
scenario hash, the TraCI wire framing and value decoding, the snapshot contract,
the status payload (including `seed` and `scenarioHash`), every command
rejection, and the `/standards` endpoint (report passthrough, failure codes,
HTTP contract).

The end-to-end test (compile the sample, run sumo, step, assert vehicles and a
signal state) is skipped unless binaries are provided:

```bash
SUMO_BIN=/path/to/sumo NETCONVERT_BIN=/path/to/netconvert \
  python -m unittest discover -s tools/sumo_bridge/tests
```

It was last run against the Rust port binaries and streamed a 20-link signal
state and 35 vehicles per step from the bundled sample.

## Limits

- One run per process; a new run means a new process.
- `--speed` pacing uses wall-clock sleeps; a slow machine simply steps slower.
- Newly departed vehicles appear from the step after they are first seen
  (discovery is a per-step id-list query, not a full-net context subscription).
- No authentication and no TLS: bind to `127.0.0.1` (the default) unless the
  network is trusted.
- Snapshots are schema v1 only. `waitingTimeS` (MVP gap G6) is deliberately not
  emitted; adding it bumps `SNAPSHOT_SCHEMA_VERSION` in both the Rust contract
  and this sidecar.
