# SUMO Lab browser client (P08)

A Vite + TypeScript + React + Three.js client for the SUMO Lab product direction. It lives
entirely under `web/` and does not change the Rust SUMO port or its default behavior.

The 3D viewport and playback are driven by the P11 browser bridge contract
(`crates/sumo_api/README.md`) over WebSocket. Every number in the metrics panel is derived
from the recorded step stream and the lane speed limits of the scene frame; the design
panels are inputs only.

## Bridge contract consumed

The client speaks the snapshot v2 contract (and still reads v1) and adds two transport frames:

| Frame | Payload |
|---|---|
| scene | `{"type":"scene","schemaVersion":1,"netXml":"<net>…</net>"}` |
| status | `{"type":"status","schemaVersion":1,"state":"running","simTimeMs":1500,"beginTimeMs":0,"endTimeMs":600000,"stepMs":1000,"speed":1,"error":null,"seed":42,"scenarioHash":"…"}` |
| step | the bare `Snapshot` object: `{"schemaVersion":2,"simTimeMs":1500,"vehicles":[…],"trafficLights":[…]}` |

Rules the client enforces:

- A frame is one complete `Snapshot`; the client records it, never re-simulates while scrubbing.
- Frames with a `schemaVersion` newer than the client supports are rejected with a visible error
  (snapshot v2, scene v1, status v1). Malformed frames report an error and leave the connection open.
- `vehicles[].waitingTimeS` is optional: a v1 payload simply has no waiting time and nothing
  reports one; nothing is invented as `0`.
- Step frames must arrive in ascending `simTimeMs`; duplicates and out-of-order frames are dropped.
- Recording is capped at 36 000 frames to bound browser memory.
- `trafficLights[].state` is displayed verbatim; the client does not invent NS/EW semantics for
  networks it has not inspected.
- A status frame with an unknown `state` is rejected rather than guessed.

## Results and comparison

`src/lib/results.ts` turns the recorded steps into one versioned `ResultsDocument` v1:

| Field | Meaning |
|---|---|
| `run` | run identity: `scenarioHash`, `seed`, `beginMs`, `endMs`, `stepMs`, `recordedSteps`, `complete` |
| `bins[]` | 1-minute windows with `values` per metric; a metric absent from a bin is not available |
| `summary[]` | ordered rows (`queue`, `delay`, `throughput`, `travelTime`, `busDelay`) with unit and sample size |
| `signals[]` | last phase/state per light plus green/amber/red seconds |
| `notes[]` | derivation caveats shown next to the numbers |

Metric definitions follow `docs/product/MVP_SPEC.md` §7, computed from the step stream only:

- **queue** — vehicles at or below 0.1 m/s (TraCI's halting threshold), maximum per bin.
- **delay** — `Σ dt · max(0, 1 − v / lane speed limit)`, the SUMO `timeLoss` analogue, per tracked vehicle.
- **throughput** — vehicles that leave the network per hour of recorded run.
- **travel time** — first-to-last observed time of vehicles that leave the network.
- **bus delay** — `delay` restricted to bus vehicle types.
- **signal state** — verbatim state string plus green/amber/red seconds (green wins over amber over
  red when one light controls several links, so the share is "some movement green").

"Use this run as baseline" stores a deep-frozen copy; later steps, edits and experiments cannot
retarget or mutate it. Comparison panels show `experiment − baseline` with units, flag runs with a
different seed or step length as not like-for-like, and keep a missing value missing instead of
treating it as zero. ## Run/edit loop

`src/lib/runLoop.ts` closes the loop. On load the client reads the bridge's active
scenario (`GET /scenario`), or a scenario JSON file picked with **Load scenario**;
its revision is the read-only baseline design. The cross-section and demand panels
edit a design; **Run** turns it into the next revision of that document
(`buildScenario`: lane count/width, curb-side bus and bicycle lanes, passenger and
bus flows rescaled to the new hourly total, everything else copied verbatim) and
POSTs it to `/run`. The bridge rebuilds the network, restarts SUMO and streams the
new run; a new scene frame clears the old recording.

The one primary button names the state: *Run baseline* / *Run experiment*,
*Building network…*, *Starting simulation…*, *Running 34%*, *Results current*, or
*Retry run* with the rejected `path: message` fields listed. Any edit after a run
tags the results **Stale** and blocks **Freeze as baseline**, which is allowed only
for a finished, current run. The results header states
`Results · rev N vs baseline rev M · same seed S · mm:ss simulated`, a generated
sentence names the largest relative change, and a Baseline | Experiment | Change |
n table replaces the single-value cards. **Reset to baseline** restores the
baseline design; **Save scenario** downloads the document the current design runs as.

The sidewalk width is not in the scenario model (MVP gap G2) and is not simulated.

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

### Real locations (OpenStreetMap)

The **Location** panel searches a place (Nominatim), lists the intersections within 200/400/800 m
that have three or more approaches, and loads the one you pick as the design to run. The bridge
fetches the OSM extract, keeps the real approach centrelines and reads lane counts, widths, speeds,
one-way rules, bus/cycle lanes and traffic signals from the OSM tags; demand is estimated from the
road class because OSM has no counts. Attribution: © OpenStreetMap contributors (ODbL). It is a
simplified study network, not a survey, and the panel says so.

Loading a location clears any baseline: results from another intersection are not comparable.

## Verify

```sh
npm run typecheck
npm test
npm run build
```

`npm run build` typechecks the project and writes the production bundle to `web/dist/`.

### 3D performance

The viewport interpolates vehicles every animation frame into typed arrays (no React state, no
per-frame allocation) and draws them as pooled `InstancedMesh`es. The streetscape (curbs, planting
buffers, sidewalks, trees, lights, shelters, crosswalks, buildings) is generated deterministically
from `net.xml` and merged or instanced into chunks of roughly 250 m, so frustum culling still works. Quality drops
automatically (pixel ratio, then shadows, then small furniture) when the frame rate stays under 50 fps.
Add `?perf` to the URL for an FPS / draw-call readout.

```sh
python scripts/fps_harness.py --headed            # needs Python playwright + websockets
```

The harness serves a synthetic signalised grid through a replay bridge, opens the production build,
and fails when the median FPS is below `--min-fps` (default 50) or the 320 px layout scrolls
sideways. Headless Chromium usually falls back to a software GPU, so use `--headed` for real numbers.

### Frame-rate benchmark

```sh
npm run perf          # 1440 + 390, 200 synthetic vehicles, writes perf/REPORT.md
npm run perf:soak     # same plus a 10 minute playback soak
```

Targets: desktop >= 60 FPS, mobile (390 wide, 4x CPU throttle) >= 30 FPS. Needs Python Playwright,
the dev server on `:5173`, and the bridge running. Exits non-zero on FAIL.

## Boundaries

- **Run** sends the current design to the bridge, which rebuilds the network with the Rust
  `netconvert`/`sumo` and restarts the run; results always describe the last run, and the panel marks
  them stale when the design has changed since.
- Standards results come from the bridge, which evaluates the active scenario with the Rust rule
  engine. The panel renders only what the bridge returns: no AASHTO text, no local rule logic, no
  compliance claim. Sidewalk width is not in the scenario model yet, so it is not simulated.
- One bridge process owns one SUMO run, so a baseline and an experiment need two runs (two sidecars,
  one captured baseline). `scenarioHash` from the status frame is the same document hash
  `tools/sumo_bridge` computes for exports.
- No persistence or accounts. The standards panel links only to public FHWA, MassDOT, and MBTA
  sources, contains no AASHTO text, and makes no compliance claim.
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
    lib/results.ts               bridge-derived results document, comparison, frozen baseline
    lib/metrics.ts               chart geometry over result bins
    lib/format.ts                metric and time formatting
    components/ThreeScene.tsx    Three.js network, vehicles, camera
    components/CrossSectionPanel.tsx
    components/DemandPanel.tsx
    components/MetricsPanel.tsx  metric cards, chart, signal state, baseline capture
    components/StandardsPanel.tsx
    data/scenarioFixtures.ts     design presets (no metrics, not bridge data)
    data/sceneSample.ts          synthetic net.xml used by tests
```
