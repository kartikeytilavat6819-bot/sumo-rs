# Mara review brief — SUMOLab browser UI

Review mode: **Full review + mockup critique**.

## Product goal

SUMOLab is a browser-based 3D traffic-planning lab. A user should be able to:

1. Open a Massachusetts intersection.
2. See and edit the road cross-section.
3. Run a SUMO-based traffic simulation.
4. Watch the traffic in 3D.
5. Understand queueing, delay, throughput, travel time, bus delay, and signal state.
6. Add a bus lane or bike lane and see the effect.
7. Compare the edited experiment against a frozen baseline.
8. See source-linked Massachusetts standards results without a false compliance claim.

## Current MVP screens

- Live product UI: `http://127.0.0.1:5173`
- Live 3D cross-section prototype: `http://127.0.0.1:5174`
- Screenshots:
  - `docs/product/web-ui-live.png` — product UI with a live 58-step run
  - `docs/product/web-ui-mockup.png` — disconnected empty state
  - `docs/product/road3d-live.png` — standalone 3D cross-section

## What we want from Mara

Review the current UI against the real task above. Be blunt, specific, and evidence-based.

Deliver:

1. **Top-screen five-question verdict**: answer, what limits it, what could change it, why trust it, what next.
2. **Severity-ranked findings** with confidence labels and a concrete fix for each. Name the element, the user effort removed, and the pattern to use.
3. **3D critique**: does the 3D view answer a question, or decorate? What should the camera, scene, overlays, and run controls do instead?
4. **Run/edit loop critique**: the UI currently replays recorded snapshots; editing the cross-section does not yet recompile and rerun. Specify the correct control flow and visible states.
5. **Metrics critique**: are the cards and chart answer-first? What should be prominent, compared, or moved behind disclosure?
6. **Standards critique**: how should evaluated, warning, exception, and not-evaluated results appear without pretending the design is fully compliant?
7. **Baseline/experiment critique**: how should a user compare two runs without holding numbers in memory?
8. **Mobile, print, accessibility, empty/loading/error states.**
9. **A proposed screen structure** for the next implementation pass.
10. **Top five changes** to implement first, in order.

Do not edit code, data, or the repository. This is a review and redesign specification.
