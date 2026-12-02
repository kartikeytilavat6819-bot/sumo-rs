# Web performance — measured 2026-12-02

- Commit: 744597e5a (current main, served by the shared Vite dev server on 5173, bridge on 8080).
- Machine: Intel i9-13900HX, 16 GB, Windows 11. Browser GPU: ANGLE Intel UHD Graphics (D3D11);
  the RTX 4060 is not used by Chromium. Intel panel refresh rate now 165 Hz.
- Method: `cd web && python perf/bench.py --headed` (headed Chromium 153), 10 s per scenario,
  200 synthetic vehicles injected into the live bridge stream. Run three times back to back.
  `web/perf/REPORT.md` and `results.json` hold run 3. Run 1's first attempt timed out waiting
  for the canvas (headed window start-up); a retry worked, so `bench.py` is unchanged.
- The machine was shared with other agents during the runs, so CPU noise is likely (run 2).

## Desktop 1440x900 (target 60 FPS; pass = FPS >= 57 and p95 <= 25 ms)

| run | playback FPS / p95 | orbit FPS / p95 | slider FPS / p95 | slider interaction p50/p95 | draws |
|---|---|---|---|---|---|
| baseline 17df8e240 | 128.9 / 8.3 | 129.1 / 8.2 | 127.8 / 8.3 | 29.2 / 39.3 ms | 24 |
| 1 | 155.1 / 12.0 | 155.9 / 12.0 | 154.7 / 12.0 | 39.2 / 52.6 ms | 26 |
| 2 | 143.2 / 12.2 | 139.2 / 18.1 | 138.8 / 17.9 | 36.7 / 54.1 ms | 26 |
| 3 | 155.9 / 12.0 | 155.5 / 12.0 | 156.7 / 6.3 | 29.2 / 36.6 ms | 26 |

Spread: average FPS 138.8–156.7, p95 frame time 6.3–18.1 ms (typically 12.0 ms).
**Desktop: PASS in all 9 scenario runs.** No long tasks on desktop.

## Mobile 390x844 (out of scope, reported only): FAIL in all runs

Average FPS 0.5–14.3 (baseline 9.0–14.1); runs 1–2 much worse than run 3, consistent with
CPU contention under 4x throttling. Not analysed further.

## Changes versus baseline (>10% flagged)

- **p95 frame time 8.3 -> 12.0 ms (+45%)** in 7 of 9 runs. Caveat: 12.0 ms is exactly two
  165 Hz vsync intervals (6.06 ms), so this means >5% of frames miss one vsync. The display now
  runs at 165 Hz (FPS rose to ~155 for the same reason), so part of this is a changed
  measurement condition, not proven code cost. Still well inside the 25 ms budget.
- **Slider interaction p95 39.3 -> 52.6 / 54.1 ms (+34–38%)** in runs 1–2; run 3 was 36.6 ms.
  Noisy, but flagged.
- Draw calls 24 -> 26 per frame (+8%, below threshold, but deterministic).

Likely causes (since 17df8e240; only two commits touch the scene):
1. `7890f1c83` `web/src/components/ThreeScene.tsx`: the default camera is pulled back
   (`focus.size * 1.55` height, was 0.72), so more of the network passes frustum culling:
   the most likely source of the +2 draws and extra per-frame GPU work.
2. `785dbbda1` `web/src/components/ThreeScene.tsx:213`: `animate()` now reads
   `mount.clientWidth/clientHeight` every frame. After a React update (slider input), that read
   forces a synchronous layout inside rAF: a plausible cause of the interaction-latency rise.

## Where a fixer should look first

1. The per-frame `clientWidth/clientHeight` read in `animate()` (commit `785dbbda1`) was removed
   on 2026-12-02: it forced a layout inside rAF after every React update. Re-measure the slider
   scenario on a machine with a display to confirm the interaction latency recovers.
2. Profile the new camera framing: check which meshes the 2 extra draws are, and whether they
   can merge or skip off-junction geometry.

## Re-measure attempt (2026-12-02, after the fixes)

The headed benchmark could not run twice in a row in that session: Chromium never created a WebGL
context (`.scene-canvas canvas` never appeared), while a manual headless load of the same app did
render. Headless numbers during a **live** 8x stream were 36-53 FPS with 3.7 s of long tasks per
8 s, and a still bridge (no streaming) gave the numbers above; neither is comparable to the headed
table, which remains the reference. `web/perf/bench.py` now opens the first approach's sliders on
multi-edge (OSM) scenarios and restarts a finished bridge run, so a retry is reproducible; the next
measurement must be headed on an idle machine with a display attached.

Not measured: soak/memory over time (`--soak`), the NVIDIA GPU, a fixed 60/144 Hz display, a quiet machine.
