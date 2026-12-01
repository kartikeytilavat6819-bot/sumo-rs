# P09 — 3D road cross-section prototype

A self-contained browser prototype that turns an editable road cross-section into a Three.js road segment. It does not load or change SUMO simulation behaviour.

## Run

Requires Node.js 22.18+ and npm (tested with Node.js 26.13.0).

```sh
cd prototypes/road3d
npm ci
npm run dev -- --host 127.0.0.1
```

Open the local URL printed by Vite. Drag to orbit, scroll to zoom, or switch to a top view. The editor changes component order, type, width, and segment length; the 3D geometry and width summary update immediately.

## Verify

```sh
npm run typecheck
npm test
npm run build
```

The production build is written to `dist/`. Tests use Node's built-in test runner and cover model centring, component order, validation, generated bounds/elevations, and invalid-model rejection.

## Model and coordinates

`src/model.ts` owns the versioned prototype input:

- `schemaVersion`: currently `1`
- `length`: segment length in metres along Z
- `components`: ordered left-to-right across X
- `width`: component width in metres
- `elevation`: top surface height in metres above Y=0

`src/geometry.ts` centres the total section at X=0, creates one extruded box per component, and generates illustrative longitudinal markings. `src/main.ts` owns the browser scene and editor.

The default 29.6 m section is an illustrative Massachusetts-style example, not a design recommendation or a standards evaluation. No AASHTO publication text is included.

## Integration limits

- `shortcut: prototype schema is local; replace it with the scenario schema when that workstream lands.`
- `shortcut: markings are illustrative because the prototype model has no travel direction or MUTCD context.`
- No intersections, curves, terrain, simulation states, persistence, or standards checks are included in P09.
- WebGL2 is required by the current Three.js renderer.
