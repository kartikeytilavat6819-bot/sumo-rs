# sumo_api — browser snapshot contract (P11)

The smallest browser-facing contract for the SUMO Lab bridge: one versioned
JSON snapshot per simulation step, plus deterministic mock data. No transport
and no changes to `sumo_core`.

## Audit of the existing TraCI server

- `crates/sumo_core/src/traci_server/` ports Eclipse SUMO's `TraCIServer`: a
  global singleton (`TraCIServer::getInstance`) opened with `--remote-port`
  (`open_socket`), speaking the binary TraCI/TCP protocol over `Ptr<Socket>`.
- It is step-driven: `process_commands` reads commands, `post_process_simulation_step`
  writes the `CMD_SIMSTEP` response and subscription cache. Clients subscribe
  to vehicle/TLS variables (for example `VAR_POSITION3D`, `VAR_ANGLE`,
  `VAR_SPEED`, `VAR_ROAD_ID`, `VAR_LANE_ID`, `VAR_LANEPOSITION`; traffic lights
  use `TL_RED_YELLOW_GREEN_STATE`, `TL_CURRENT_PHASE`, `VAR_NAME`).
- It has no HTTP/WebSocket/browser surface and no JSON serialization. Browsers
  cannot speak the binary socket protocol, so a bridge must sit in front of it.
- The port contains known `shortcut:` behaviour (for example a failing
  subscription is dropped so a step still completes); this crate does not rely
  on or change any of it.

## Contract

Schema version: `2` (`*SNAPSHOT_SCHEMA_VERSION`). JSON keys are camelCase.
Units: metres, m/s, degrees, milliseconds, seconds. Coordinates are SUMO network
coordinates; `angleDeg` is 0 = north, clockwise. Clients reject a payload whose
`schemaVersion` is newer than they understand; v1 payloads still parse, they
just have no `waitingTimeS`.

```json
{
  "schemaVersion": 2,
  "simTimeMs": 1500,
  "vehicles": [
    {
      "id": "mock-car",
      "typeId": "car",
      "x": -73.0,
      "y": 0.0,
      "angleDeg": 270.0,
      "speedMps": 8.0,
      "roadId": "east",
      "laneId": "east_0",
      "lanePositionM": 2.0,
      "waitingTimeS": 12.5
    }
  ],
  "trafficLights": [
    {
      "id": "mock-intersection",
      "phaseIndex": 0,
      "phaseName": "NS green",
      "state": "GGrr"
    }
  ]
}
```

Rules:

- `schemaVersion` changes on any removed/renamed field or unit/meaning change.
- `state` has one character per controlled link, matching SUMO/TraCI.
- Vehicle ids are unique within a snapshot.
- The payload is a complete snapshot, not a delta; a dropped message cannot
  corrupt browser state.
- `waitingTimeS` is seconds of accumulated waiting time (SUMO's
  `VAR_ACCUMULATED_WAITING_TIME`), one decimal at most. It is omitted when the
  bridge does not know it — never sent as `0`, which would claim the vehicle
  has never waited.

Mapping to a future TraCI adapter (not implemented here): vehicle fields map to
`VAR_POSITION3D`/`VAR_ANGLE`/`VAR_SPEED`/`VAR_ROAD_ID`/`VAR_LANE_ID`/
`VAR_LANEPOSITION`/`VAR_TYPE_ID`/`VAR_ACCUMULATED_WAITING_TIME`; traffic-light
fields map to `TL_CURRENT_PHASE`/`VAR_NAME`/`TL_RED_YELLOW_GREEN_STATE`.

## Mock data

`mock_snapshot(sim_time_ms)` returns a deterministic 150 m east-west scene:
three vehicles (car, bus, bike) and one four-link signal on a 32 s cycle. The
same time always produces the same payload, so frontend and bridge tests agree.

## Check

```
CARGO_TARGET_DIR=<private dir> CARGO_BUILD_JOBS=2 cargo test -p sumo_api
```

## Limits (deliberate)

- No WebSocket/SSE/HTTP server; that belongs to an integration task.
- No metrics aggregation (delay, queue, throughput); the browser can derive
  display values from vehicles, and richer metrics need a product-owned schema.
- No live TraCI adapter: mock data first, as scoped. TraCI values are read via
  the existing server, never written by this crate.
