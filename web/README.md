# SUMO Lab browser scaffold (P08)

A self-contained Vite + TypeScript + React + Three.js scaffold for the SUMO Lab product direction. It lives entirely under `web/` and does not change the Rust SUMO port or its default behavior.

## What is included

- Responsive workspace with preserved baseline and editable experiment selection.
- Mock road cross-section controls for lane count, lane width, sidewalk width, bus lanes, and bicycle lanes.
- Deterministic Three.js intersection preview with orbit/top cameras, signal phases, vehicles, and playback controls.
- Mock demand controls that change visible vehicle density.
- Illustrative baseline/experiment metrics and comparison chart.
- Source-linked standards placeholders that explicitly report **not evaluated**.
- Unit tests for deterministic preview logic, metric interpolation, formatting, and scaffold rendering.

## Run

Requires Node.js 22.12 or newer.

```sh
cd web
npm install
npm run dev
```

Open the local URL printed by Vite (default `http://127.0.0.1:5173`).

## Verify

```sh
npm run typecheck
npm test
npm run build
npm run preview
```

`npm run build` typechecks the project and writes the production bundle to `web/dist/`.

## Boundaries

- All scenario data is typed mock data in `src/data/mockScenario.ts`.
- Playback is deterministic for a given scenario and timestamp; it is not a SUMO simulation.
- Geometry and demand edits do not recalculate the fixed illustrative metrics.
- There is no persistence, backend, TraCI/WebSocket connection, or standards rule evaluation.
- The standards panel links only to public FHWA, MassDOT, and MBTA sources. It contains no AASHTO publication text and makes no compliance claim.

## Structure

```text
web/
  src/
    App.tsx                         workspace state and layout
    components/ThreeScene.tsx       Three.js mock intersection
    components/CrossSectionPanel.tsx
    components/DemandPanel.tsx
    components/MetricsPanel.tsx
    components/StandardsPanel.tsx
    data/mockScenario.ts            typed baseline/experiment fixtures
    lib/mockSimulation.ts           deterministic preview and chart logic
    lib/format.ts                   metric and time formatting
```
