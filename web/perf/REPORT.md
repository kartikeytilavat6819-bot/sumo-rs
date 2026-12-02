# Web performance report

- Date: 2026-12-02T15:43:30+00:00  URL: http://127.0.0.1:5173  Host: Windows AMD64
- Chromium 153.0.8010.12 (headed), 10 s per scenario, 200 synthetic vehicles on the live scene
- Pass rule: avg FPS >= 95% of target and p95 frame time <= 1.5x budget. Mobile = 390x844 @3x DPR, touch, 4x CPU throttle.
- Interaction = slider key press to next painted frame (includes ~1 CDP round trip); slow events = Event Timing entries >= 16 ms.

## desktop-1440 (target 60 FPS)

GPU: ANGLE (Intel, Intel(R) UHD Graphics (0x0000A788) Direct3D11 vs_5_0 ps_5_0, D3D11); recording 60 s; Vite HMR updates during run: 0

| scenario | FPS | p50 ms | p95 ms | max ms | long tasks (total ms) | draws/frame | JS heap MB | slow events (max ms) | interaction p50/p95 ms | result |
|---|---|---|---|---|---|---|---|---|---|---|
| playback | 155.9 | 6.1 | 12.0 | 18.2 | 0 (0) | 26.0 | 104.89 -> 108.35 | 0 (0) | - | PASS |
| camera_orbit | 155.5 | 6.1 | 12.0 | 12.3 | 0 (0) | 26.0 | 111.09 -> 109.51 | 442 (24) | - | PASS |
| cross_section_slider | 156.7 | 6.1 | 6.3 | 30.3 | 0 (0) | 26.0 | 114.27 -> 103.59 | 163 (48) | 29.2/36.6 | PASS |

## mobile-390 (target 30 FPS)

GPU: ANGLE (Intel, Intel(R) UHD Graphics (0x0000A788) Direct3D11 vs_5_0 ps_5_0, D3D11); recording 60 s; Vite HMR updates during run: 0

| scenario | FPS | p50 ms | p95 ms | max ms | long tasks (total ms) | draws/frame | JS heap MB | slow events (max ms) | interaction p50/p95 ms | result |
|---|---|---|---|---|---|---|---|---|---|---|
| playback | 12.9 | 96.9 | 175.7 | 430.2 | 66 (7967) | 19.1 | 114.06 -> 102.69 | 0 (0) | - | FAIL |
| camera_orbit | 14.3 | 36.4 | 157.6 | 218.2 | 75 (8058) | 17.0 | 117.43 -> 114.19 | 221 (328) | - | FAIL |
| cross_section_slider | 10.9 | 84.9 | 248.5 | 430.2 | 69 (7957) | 17.0 | 123.72 -> 111.6 | 26 (432) | 421.0/547.8 | FAIL |

**Overall: FAIL**
