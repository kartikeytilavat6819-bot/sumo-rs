# Web performance report

- Date: 2026-12-02T02:14:18+00:00  URL: http://127.0.0.1:5173  Host: Windows AMD64
- Chromium 153.0.8010.12 (headed), 10 s per scenario, 200 synthetic vehicles on the live scene
- Pass rule: avg FPS >= 95% of target and p95 frame time <= 1.5x budget. Mobile = 390x844 @3x DPR, touch, 4x CPU throttle.
- Interaction = slider key press to next painted frame (includes ~1 CDP round trip); slow events = Event Timing entries >= 16 ms.

## desktop-1440 (target 60 FPS)

GPU: ANGLE (Intel, Intel(R) UHD Graphics (0x0000A788) Direct3D11 vs_5_0 ps_5_0, D3D11); recording 60 s; Vite HMR updates during run: 0

| scenario | FPS | p50 ms | p95 ms | max ms | long tasks (total ms) | draws/frame | JS heap MB | slow events (max ms) | interaction p50/p95 ms | result |
|---|---|---|---|---|---|---|---|---|---|---|
| playback | 128.9 | 7.8 | 8.3 | 23.5 | 0 (0) | 24.0 | 99.66 -> 106.06 | 0 (0) | - | PASS |
| camera_orbit | 129.1 | 7.7 | 8.2 | 14.9 | 0 (0) | 24.0 | 108.61 -> 121.64 | 361 (32) | - | PASS |
| cross_section_slider | 127.8 | 7.7 | 8.3 | 23.2 | 0 (0) | 24.0 | 101.44 -> 123.15 | 205 (40) | 29.2/39.3 | PASS |

## mobile-390 (target 30 FPS)

GPU: ANGLE (Intel, Intel(R) UHD Graphics (0x0000A788) Direct3D11 vs_5_0 ps_5_0, D3D11); recording 60 s; Vite HMR updates during run: 0

| scenario | FPS | p50 ms | p95 ms | max ms | long tasks (total ms) | draws/frame | JS heap MB | slow events (max ms) | interaction p50/p95 ms | result |
|---|---|---|---|---|---|---|---|---|---|---|
| playback | 9.0 | 123.0 | 227.4 | 521.9 | 49 (8428) | 18.1 | 122.22 -> 98.07 | 0 (0) | - | FAIL |
| camera_orbit | 14.1 | 38.8 | 141.8 | 168.2 | 75 (8159) | 16.0 | 113.98 -> 102.85 | 227 (400) | - | FAIL |
| cross_section_slider | 12.7 | 85.5 | 224.0 | 336.8 | 81 (7778) | 16.0 | 108.39 -> 111.99 | 32 (336) | 327.7/432.4 | FAIL |

**Overall: FAIL**
