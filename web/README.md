# SUMO Lab browser client (P08)

A Vite + TypeScript + React + Three.js client for the SUMO Lab product direction. It lives
entirely under `web/` and does not change the Rust SUMO port or its default behavior.

The 3D viewport and playback are driven by the P11 browser bridge contract
(`crates/sumo_api/README.md`) over WebSocket. The design panels and the metrics chart are
illustrative fixtures; they are labeled as such in the UI.

## Bridge contract consumed

The client speaks the snapshot v1 contract and adds one transport frame for scene loading:

| Frame | Payload |
|---|---|
| scene | `{"type":"scene","schemaVersion":1,"netXml":"<net>…</net>"}` |
| step | the bare `Snapshot` object: `{"schemaVersion":1,"simTimeMs":1500,"vehicles":[…],"trafficLights":[…]}` |

Rules the client enforces:

- A frame is one complete `Snapshot`; the client records it, never re-simulates while scrubbing.
- Frames with a `schemaVersion` newer than the client supports are rejected with a visible error
  (snapshot v1, scene v1). Malformed frames report an error and leave the connection open.
- Step frames must arrive in ascending `simTimeMs`; duplicates and out-of-order frames are dropped.
- Recording is capped at 36 000 frames to bound browser memory.
- `trafficLights[].state` is displayed verbatim; the client does not invent NS/EW semantics for
  networks it has not inspected.

### Scene loading

`netXml` is parsed by `src/lib/netScene.ts`, which reads lane shapes and widths plus junction
positions. `tlLogic` is ignored because signal states come from the snapshot stream. SUMO
coordinates (`y` north) map to Three.js `x`/`-z`; vehicle headings are converted from SUMO's
0 = north, clockwise convention.

### Endpoint

Default: `ws://127.0.0.1:8080`. Override at build time:

```sh
VITE_BRIDGE_URL=ws://localhost:9001 npm run build
```

The sidebar shows connection state (`Connecting`, `Connected`, `Disconnected`, `Connection error`),
the endpoint or error text, and a **Reconnect** button.

### Standards results

The Standards panel asks the bridge for the active scenario's report:

- `GET {http://host:port}/standards` — derived from `VITE_BRIDGE_URL` by swapping `ws`→`http`
  and `/ws`→`/standards`.
- The report is validated (`src/lib/standards.ts`); a newer `schemaVersion` is rejected with a
  message instead of being half-read, and an outcome outside the rule-engine set is a protocol error.
- The panel shows the four headline counts (evaluated with passed/error, warning, exception,
  not evaluated with its two sub-counts), the "N rules evaluated, M not evaluated. Not a
  compliance determination." header, and per rule its citation, source document, applicability and
  the scenario inputs it read. It opens on errors/warnings/exceptions and can show any outcome.
- If the bridge is unreachable or has no evaluator binary, the panel says so and keeps every rule
  as not evaluated. It never invents a result.

## Playback

- **Play / pause**: advances the playhead through recorded steps; at the end the playhead follows
  the newest recorded step.
- **Step back / forward**: pauses and moves to the previous or next recorded step.
- **Reset**: returns to the first recorded step and pauses.
- **Timeline**: scrubbing pauses playback and only selects a recorded time.
- **Speed**: 0.25× to 8×, applied to playback only.
- **Vehicle interpolation**: positions, headings (shortest arc), speeds, and lane offsets are
  interpolated between surrounding snapshots so playback is smooth between steps. Signals use the
  later step because states are discrete.

## Run

Requires Node.js 22.12 or newer.

```sh
cd web
npm ci
npm run dev
```

Open the local URL printed by Vite (default `http://127.0.0.1:5173`). Without a bridge the viewport
shows a "waiting for a SUMO network" state; it never falls back to invented vehicles.

## Verify

```sh
npm run typecheck
npm test
npm run build
```

`npm run build` typechecks the project and writes the production bundle to `web/dist/`.

## Boundaries

- No run request, scenario compiler, or results document is defined by the P11 contract yet, so
  cross-section and demand edits are design inputs that are not sent to the bridge, and the metrics
  chart remains an explicitly illustrative fixture.
- Standards results come from the bridge, which evaluates the active scenario with the Rust rule
  engine. The panel renders only what the bridge returns: no AASHTO text, no local rule logic, no
  compliance claim. Edits made in the browser are not yet in a P10 scenario document, so they are
  not re-evaluated until the frontend owns one.
- `src/data/sceneSample.ts` is a hand-authored synthetic test scene, not an exported project.
- No auto-reconnect: use the **Reconnect** button.

## Structure

```text
web/
  src/
    App.tsx                      workspace, playback controls, connection status
    lib/bridge.ts                WebSocket client, frame validation, recording hook
    lib/timeline.ts              snapshot recording, interpolation, step seeking
    lib/netScene.ts              net.xml scene reader and coordinate mapping
    lib/crossSection.ts          design cross-section geometry
    lib/metrics.ts               illustrative metric interpolation and chart points
    lib/format.ts                metric and time formatting
    components/ThreeScene.tsx    Three.js network, vehicles, camera
    components/CrossSectionPanel.tsx
    components/DemandPanel.tsx
    components/MetricsPanel.tsx
    components/StandardsPanel.tsx
    data/scenarioFixtures.ts     illustrative presets (not bridge data)
    data/sceneSample.ts          synthetic net.xml used by tests
```
