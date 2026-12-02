"""Chromium performance benchmark + soak test for the SUMO Lab web app.

Usage (app and bridge must already be running, e.g. `npm run dev`):
  npm run perf                 # 1440 + 390 benchmark, writes perf/REPORT.md + perf/results.json
  npm run perf:soak            # same, plus a 10 min playback soak at 1440
  python perf/bench.py --url http://127.0.0.1:5173 --seconds 10 --soak 0 --vehicles 200 --headed

Load: the live bridge's scene (netXml) and status pass through unchanged; its snapshot stream is replaced
by a 60 s recording of N synthetic vehicles driving the scene's real lanes (default 200, the MVP_SPEC
playback target). `--vehicles 0` uses the bridge's own snapshots instead.

Targets: desktop (1440x900) >= 60 FPS, mobile (390x844 @3x, 4x CPU throttle) >= 30 FPS.
A scenario passes when avg FPS >= 95% of target (vsync jitter) and p95 frame time <= 1.5x the frame budget.
"""

import argparse
import json
import math
import platform
import re
import sys
import time
import xml.etree.ElementTree as ET
from datetime import datetime, timezone
from pathlib import Path

from playwright.sync_api import sync_playwright

HERE = Path(__file__).resolve().parent

# Instruments the page before app code runs: rAF frame timestamps, WebGL draw calls, long tasks, Event Timing.
INIT_SCRIPT = """
(() => {
  const P = (window.__perf = { frames: [], draws: 0, longTasks: [], events: [], recording: false });
  const tick = (t) => { if (P.recording) P.frames.push(t); requestAnimationFrame(tick); };
  requestAnimationFrame(tick);
  for (const C of [window.WebGLRenderingContext, window.WebGL2RenderingContext]) {
    if (!C) continue;
    for (const name of ['drawArrays', 'drawElements', 'drawArraysInstanced', 'drawElementsInstanced', 'drawRangeElements']) {
      const orig = C.prototype[name];
      if (!orig) continue;
      C.prototype[name] = function (...args) { if (P.recording) P.draws++; return orig.apply(this, args); };
    }
  }
  try {
    new PerformanceObserver((l) => { if (P.recording) for (const e of l.getEntries()) P.longTasks.push(e.duration); })
      .observe({ type: 'longtask', buffered: false });
  } catch {}
  try {
    new PerformanceObserver((l) => { if (P.recording) for (const e of l.getEntries()) P.events.push(e.duration); })
      .observe({ type: 'event', durationThreshold: 16, buffered: false });
  } catch {}
  P.start = () => { P.frames = []; P.draws = 0; P.longTasks = []; P.events = []; P.recording = true; };
  P.stop = () => { P.recording = false; return { frames: P.frames, draws: P.draws, longTasks: P.longTasks, events: P.events }; };
})();
"""

VIEWPORTS = {
    "desktop-1440": dict(viewport={"width": 1440, "height": 900}, device_scale_factor=1, target=60, throttle=1),
    "mobile-390": dict(viewport={"width": 390, "height": 844}, device_scale_factor=3, is_mobile=True, has_touch=True,
                       target=30, throttle=4),
}


def synthetic_frames(net_xml, n, seconds=60.0, step_ms=100):
    """Snapshot v1 frames with n vehicles driving along the scene's real lanes (no bridge sim needed)."""
    root = ET.fromstring(net_xml)
    lanes = []
    for edge in root.iter("edge"):
        if edge.get("function") == "internal":
            continue
        for lane in edge.iter("lane"):
            pts = [tuple(map(float, xy.split(",")[:2])) for xy in lane.get("shape", "").split()]
            segs = [(a, b, math.dist(a, b)) for a, b in zip(pts, pts[1:]) if math.dist(a, b) > 0]
            if segs:
                lanes.append((edge.get("id"), lane.get("id"), segs, sum(x[2] for x in segs)))
    if not lanes:
        raise RuntimeError("scene netXml has no drivable lanes")
    tls = [(t.get("id"), [(float(ph.get("duration")), ph.get("state"), ph.get("name") or "") for ph in t.iter("phase")])
           for t in root.iter("tlLogic")]
    per_lane = math.ceil(n / len(lanes))
    frames = []
    for k in range(int(seconds * 1000 / step_ms) + 1):
        t = k * step_ms / 1000
        vehicles = []
        for i in range(n):
            road, lane_id, segs, length = lanes[i % len(lanes)]
            s = ((i // len(lanes)) * length / per_lane + 8.0 * t) % length
            pos = s
            for (ax, ay), (bx, by), d in segs:
                if pos <= d:
                    break
                pos -= d
            f = min(pos / d, 1.0)
            vehicles.append({"id": f"veh{i}", "typeId": "bus" if i % 10 == 0 else "passenger",
                             "x": round(ax + (bx - ax) * f, 2), "y": round(ay + (by - ay) * f, 2),
                             "angleDeg": round(math.degrees(math.atan2(bx - ax, by - ay)) % 360, 1),
                             "speedMps": 8.0, "roadId": road, "laneId": lane_id, "lanePositionM": round(s, 2)})
        lights = []
        for tl_id, phases in tls:
            rem = t % (sum(p[0] for p in phases) or 1)
            for idx, (dur, state, name) in enumerate(phases):
                if rem < dur:
                    break
                rem -= dur
            lights.append({"id": tl_id, "phaseIndex": idx, "phaseName": name, "state": state})
        frames.append({"schemaVersion": 1, "simTimeMs": k * step_ms, "vehicles": vehicles, "trafficLights": lights})
    return frames


def install_synthetic_bridge(page, n):
    """Pass the live bridge's connected/scene/status frames through; replace its snapshots with n synthetic vehicles."""
    def handler(ws):
        server = ws.connect_to_server()

        def from_server(msg):
            data = json.loads(msg)
            if data.get("type") in ("connected", "scene", "status"):
                ws.send(msg)
            if data.get("type") == "scene":
                for frame in synthetic_frames(data["netXml"], n):
                    ws.send(json.dumps(frame))
        server.on_message(from_server)
    page.route_web_socket(re.compile(r"/ws$"), handler)


def pct(values, p):
    if not values:
        return 0.0
    s = sorted(values)
    return s[min(len(s) - 1, int(round(p / 100 * (len(s) - 1))))]


def summarize(raw, target):
    f = raw["frames"]
    deltas = [b - a for a, b in zip(f, f[1:])]
    span_s = (f[-1] - f[0]) / 1000 if len(f) > 1 else 0
    fps = (len(f) - 1) / span_s if span_s else 0.0
    p95 = pct(deltas, 95)
    out = {
        "fps": round(fps, 1),
        "frame_ms_p50": round(pct(deltas, 50), 2),
        "frame_ms_p95": round(p95, 2),
        "frame_ms_max": round(max(deltas), 2) if deltas else 0,
        "long_tasks": len(raw["longTasks"]),
        "long_task_ms_total": round(sum(raw["longTasks"]), 1),
        "draw_calls_per_frame": round(raw["draws"] / max(1, len(f)), 1),
        "slow_events": len(raw["events"]),  # Event Timing entries >= 16 ms (pointer/key/input handlers)
        "event_ms_max": round(max(raw["events"]), 1) if raw["events"] else 0,
    }
    out["pass"] = fps >= 0.95 * target and p95 <= 1.5 * 1000 / target
    return out


def heap_mb(cdp, gc=False):
    if gc:
        cdp.send("HeapProfiler.collectGarbage")
    m = {x["name"]: x["value"] for x in cdp.send("Performance.getMetrics")["metrics"]}
    return round(m["JSHeapUsedSize"] / 2**20, 2)


def timeline(page):
    return page.get_by_role("slider", name="Playback timeline")


def rewind_and_play(page, margin_ms=15000):
    """The app holds the playhead at the last frame while 'playing', so rewind before each measured window."""
    t = timeline(page)
    if float(t.get_attribute("max") or 0) - float(t.input_value() or 0) < margin_ms:
        page.get_by_role("button", name="Reset playback").click()
    if page.get_by_role("button", name="Pause playback").count() == 0:
        page.get_by_role("button", name="Play recorded steps").click()
    page.get_by_role("button", name="Pause playback").wait_for(timeout=5000)


def measure(page, cdp, seconds, target, action=None):
    rewind_and_play(page)
    page.evaluate("window.__perf.start()")
    heap0 = heap_mb(cdp)
    end = time.monotonic() + seconds
    i = 0
    while time.monotonic() < end:
        if action:
            action(i)
            i += 1
        else:
            page.wait_for_timeout(250)
    raw = page.evaluate("window.__perf.stop()")
    out = summarize(raw, target)
    out["heap_mb_start"], out["heap_mb_end"] = heap0, heap_mb(cdp)
    return out


def orbit_action(page):
    box = page.locator(".scene-canvas canvas").bounding_box()
    cx, cy = box["x"] + box["width"] / 2, box["y"] + box["height"] / 2
    r = min(box["width"], box["height"]) / 4

    def act(i):
        page.mouse.move(cx, cy)
        page.mouse.down()
        for k in range(20):  # one 20-step sweep per action, alternating direction
            dx = r * (k / 19) * (1 if i % 2 == 0 else -1)
            page.mouse.move(cx + dx, cy + dx * 0.15)
        page.mouse.up()
    return act


def slider_action(page):
    page.locator("button.scenario-button", has_text="Experiment").click()
    page.get_by_role("tab", name=re.compile("Geometry|Cross-section")).first.click()
    # A multi-edge scenario (an OpenStreetMap junction) lists one <details> per
    # approach; open the first so its lane-width slider exists.
    approach = page.locator("details.approach")
    if approach.count():
        approach.first.locator("summary").click()
    slider = page.locator('label:has-text("lane width") input[type=range]').first
    slider.wait_for(timeout=5000)
    if slider.is_disabled():
        raise RuntimeError("lane-width slider disabled; Experiment scenario not selected")
    latencies = []

    def act(i):
        slider.focus()
        key = "ArrowRight" if (i // 8) % 2 == 0 else "ArrowLeft"  # sweep 8 steps up, 8 down
        t0 = time.perf_counter()
        page.keyboard.press(key)
        # Key press -> React commit -> next painted frame (two rAFs); includes ~1 CDP round trip.
        page.evaluate("() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
        latencies.append((time.perf_counter() - t0) * 1000)
        page.wait_for_timeout(50)
    act.latencies = latencies
    return act


def run_viewport(pw_browser, url, cfg, seconds, soak_s, vehicles):
    target, throttle = cfg["target"], cfg["throttle"]
    ctx = pw_browser.new_context(**{k: v for k, v in cfg.items() if k not in ("target", "throttle")})
    ctx.add_init_script(INIT_SCRIPT)
    page = ctx.new_page()
    errors, hmr = [], []
    page.on("pageerror", lambda e: errors.append(str(e)))
    # The live dev server is shared: count Vite HMR updates that land while we measure.
    page.on("console", lambda m: hmr.append(m.text) if m.text.startswith(("[vite] hot updated", "[vite] page reload")) else None)
    cdp = ctx.new_cdp_session(page)
    cdp.send("Performance.enable")
    if vehicles:
        install_synthetic_bridge(page, vehicles)
    page.goto(url)
    page.locator(".scene-canvas canvas").wait_for(timeout=30000)
    # The app records frames only while a run streams. If the bridge's run is
    # finished (or was never started), ask it to restart on its active scenario
    # so playback has a timeline to move along.
    page.wait_for_timeout(1500)
    span = page.evaluate("""() => { const t = document.querySelector('input[aria-label="Playback timeline"]');
        return t ? Number(t.max) - Number(t.min) : 0; }""")
    if span < 2000:
        page.evaluate("""async () => {
            const active = await (await fetch('http://127.0.0.1:8080/scenario')).json();
            await fetch('http://127.0.0.1:8080/run', {
                method: 'POST', headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ scenario: active.scenario }),
            });
        }""")
    page.wait_for_function("() => { const t = document.querySelector('input[aria-label=\"Playback timeline\"]');"
                           " return t && !t.disabled && Number(t.max) - Number(t.min) >= 2000; }", timeout=90000)
    gpu = page.evaluate("""() => { const gl = document.querySelector('.scene-canvas canvas').getContext('webgl2');
        const ext = gl && gl.getExtension('WEBGL_debug_renderer_info');
        return ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : (gl ? gl.getParameter(gl.RENDERER) : 'none'); }""")
    page.wait_for_timeout(1500)  # warm-up: shader compile, vehicle meshes
    if throttle > 1:
        cdp.send("Emulation.setCPUThrottlingRate", {"rate": throttle})

    res = {"viewport": cfg["viewport"], "dpr": cfg["device_scale_factor"], "cpu_throttle": throttle,
           "target_fps": target, "gpu": gpu, "timeline_ms": float(timeline(page).get_attribute("max") or 0),
           "scenarios": {}}
    try:
        measure_all(page, cdp, res, seconds, target, soak_s)
    except Exception as e:  # e.g. an HMR edit removed a control mid-run; keep the partial results
        res["error"] = f"{type(e).__name__}: {str(e).splitlines()[0]}"
    res["hmr_updates"] = len(hmr)
    res["page_errors"] = errors
    ctx.close()
    return res


def measure_all(page, cdp, res, seconds, target, soak_s):
    res["scenarios"]["playback"] = measure(page, cdp, seconds, target)
    res["scenarios"]["camera_orbit"] = measure(page, cdp, seconds, target, orbit_action(page))
    act = slider_action(page)
    s = measure(page, cdp, seconds, target, act)
    s["interaction_ms_p50"] = round(pct(act.latencies, 50), 1)
    s["interaction_ms_p95"] = round(pct(act.latencies, 95), 1)
    s["interactions"] = len(act.latencies)
    res["scenarios"]["cross_section_slider"] = s

    if soak_s:
        samples = []
        h0 = heap_mb(cdp, gc=True)
        start = time.monotonic()
        while time.monotonic() - start < soak_s:
            w = measure(page, cdp, min(10, soak_s), target)
            samples.append({"t_s": round(time.monotonic() - start), "fps": w["fps"],
                            "frame_ms_p95": w["frame_ms_p95"], "long_tasks": w["long_tasks"],
                            "heap_mb": heap_mb(cdp, gc=True)})
            growth = samples[-1]["heap_mb"] - h0
            min_fps = min(x["fps"] for x in samples)
            # Updated every window so a mid-soak failure keeps what was measured.
            res["soak"] = {"seconds": samples[-1]["t_s"], "heap_mb_after_gc_start": h0,
                           "heap_mb_after_gc_end": samples[-1]["heap_mb"], "heap_growth_mb": round(growth, 2),
                           "min_window_fps": min_fps, "samples": samples,
                           # >10 MB retained heap growth after forced GC over the soak is treated as a leak.
                           "pass": growth <= 10 and min_fps >= 0.95 * target}


def report_md(results):
    lines = ["# Web performance report", "",
             f"- Date: {results['date']}  URL: {results['url']}  Host: {results['host']}",
             f"- Chromium {results['browser']} ({'headed' if results['headed'] else 'headless'}), "
             f"{results['seconds']} s per scenario, "
             + (f"{results['vehicles']} synthetic vehicles on the live scene" if results["vehicles"]
                else "live bridge snapshots"),
             "- Pass rule: avg FPS >= 95% of target and p95 frame time <= 1.5x budget. "
             "Mobile = 390x844 @3x DPR, touch, 4x CPU throttle.",
             "- Interaction = slider key press to next painted frame (includes ~1 CDP round trip); "
             "slow events = Event Timing entries >= 16 ms.", ""]
    for name, r in results["viewports"].items():
        lines += [f"## {name} (target {r['target_fps']} FPS)", "",
                  f"GPU: {r['gpu']}; recording {r['timeline_ms'] / 1000:.0f} s; "
                  f"Vite HMR updates during run: {r['hmr_updates']}", "",
                  "| scenario | FPS | p50 ms | p95 ms | max ms | long tasks (total ms) | draws/frame | JS heap MB "
                  "| slow events (max ms) | interaction p50/p95 ms | result |",
                  "|---|---|---|---|---|---|---|---|---|---|---|"]
        for sc, s in r["scenarios"].items():
            inter = f"{s['interaction_ms_p50']}/{s['interaction_ms_p95']}" if "interaction_ms_p95" in s else "-"
            lines.append(f"| {sc} | {s['fps']} | {s['frame_ms_p50']} | {s['frame_ms_p95']} | {s['frame_ms_max']} | "
                         f"{s['long_tasks']} ({s['long_task_ms_total']}) | {s['draw_calls_per_frame']} | "
                         f"{s['heap_mb_start']} -> {s['heap_mb_end']} | {s['slow_events']} ({s['event_ms_max']}) | "
                         f"{inter} | {'PASS' if s['pass'] else 'FAIL'} |")
        if "soak" in r:
            k = r["soak"]
            lines += ["", f"Soak {k['seconds']:.0f} s playback: JS heap after GC {k['heap_mb_after_gc_start']} -> "
                      f"{k['heap_mb_after_gc_end']} MB (growth {k['heap_growth_mb']} MB, limit 10), min 10 s-window FPS "
                      f"{k['min_window_fps']} — {'PASS' if k['pass'] else 'FAIL'}"]
        if "error" in r:
            lines += ["", f"ABORTED: {r['error']}"]
        if r["page_errors"]:
            lines += ["", "Page errors: " + "; ".join(r["page_errors"][:5])]
        lines.append("")
    lines.append(f"**Overall: {'PASS' if results['pass'] else 'FAIL'}**")
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", default="http://127.0.0.1:5173")
    ap.add_argument("--seconds", type=float, default=10)
    ap.add_argument("--soak", type=float, default=0, help="soak seconds at 1440 (0 = skip)")
    ap.add_argument("--vehicles", type=int, default=200,
                    help="synthetic vehicles on the live scene's lanes (0 = use the bridge's own snapshots)")
    ap.add_argument("--headed", action="store_true")
    ap.add_argument("--out", default=str(HERE))
    a = ap.parse_args()
    sys.stdout.reconfigure(encoding="utf-8")
    with sync_playwright() as pw:
        browser = pw.chromium.launch(headless=not a.headed,
                                     args=["--enable-gpu", "--ignore-gpu-blocklist", "--enable-unsafe-swiftshader"])
        results = {"date": datetime.now(timezone.utc).isoformat(timespec="seconds"), "url": a.url,
                   "host": f"{platform.system()} {platform.machine()}", "browser": browser.version,
                   "headed": a.headed, "seconds": a.seconds, "vehicles": a.vehicles, "viewports": {}}
        for name, cfg in VIEWPORTS.items():
            soak = a.soak if name == "desktop-1440" else 0
            print(f"{name}: measuring...", flush=True)
            results["viewports"][name] = run_viewport(browser, a.url, cfg, a.seconds, soak, a.vehicles)
        browser.close()
    vps = results["viewports"].values()
    results["pass"] = all("error" not in r and r.get("soak", {"pass": True})["pass"]
                          and all(s["pass"] for s in r["scenarios"].values()) for r in vps)
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    (out / "results.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    md = report_md(results)
    (out / "REPORT.md").write_text(md, encoding="utf-8")
    print(md)
    return 0 if results["pass"] else 1


if __name__ == "__main__":
    sys.exit(main())
