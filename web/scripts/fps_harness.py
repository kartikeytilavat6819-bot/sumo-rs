"""FPS / quality harness for the 3D viewport.

Builds the web app against a synthetic replay bridge, opens it in Chromium and
reads `window.__sumoScene` (fps, draw calls, triangles, quality level).

The replay bridge serves a generated N x N signalised grid (two lanes per
direction, a bus lane, junction shapes and tl connections) and streams 10 Hz
snapshots from a tiny queueing model, so the renderer sees queues, signal
changes, buses and bikes. It is a load generator, not a traffic model.

Usage (from web/):
    python scripts/fps_harness.py [--grid 4] [--seconds 20] [--min-fps 50]
                                  [--headed] [--screenshot out.png]

Needs: node/npm (deps installed), Python `playwright` and `websockets`.
Exit code 1 when the median FPS is under --min-fps or the 320 px layout
scrolls horizontally.
"""

from __future__ import annotations

import argparse
import asyncio
import json
import math
import os
import random
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

SPACING = 120.0
RADIUS = 9.0
LANE_W = 3.2
CYCLE_S = 60.0
STEP_S = 0.1


def lane_offset(k: int) -> float:
    """Right offset of lane k from the road centre (lane 0 is outermost/right)."""
    return (1.5 - k) * LANE_W


def node_xy(i: int, j: int) -> tuple[float, float]:
    return i * SPACING, j * SPACING


def axis_green(i: int, j: int, t: float, axis: str) -> str:
    """'G', 'y' or 'r' for the NS or EW approaches of node (i, j) at time t."""
    phase = (t + (i + j) * 7.0) % CYCLE_S
    ns = 'G' if phase < 27 else 'y' if phase < 30 else 'r'
    ew = 'r' if phase < 30 else 'G' if phase < 57 else 'y'
    return ns if axis == 'NS' else ew


def build_net(n: int) -> tuple[str, list[dict]]:
    """Net XML plus corridor descriptions used by the vehicle model."""
    edges, conns, junctions, corridors = [], [], [], []
    link_count = {}
    directions = [((1, 0), 'EW'), ((-1, 0), 'EW'), ((0, 1), 'NS'), ((0, -1), 'NS')]
    for i in range(n):
        for j in range(n):
            x, y = node_xy(i, j)
            shape = f"{x-RADIUS},{y-RADIUS} {x+RADIUS},{y-RADIUS} {x+RADIUS},{y+RADIUS} {x-RADIUS},{y+RADIUS}"
            junctions.append(f'<junction id="J{i}_{j}" type="traffic_light" x="{x}" y="{y}" shape="{shape}"/>')
            link_count[(i, j)] = 0
    for i in range(n):
        for j in range(n):
            for (dx, dy), _axis in directions:
                ti, tj = i + dx, j + dy
                if not (0 <= ti < n and 0 <= tj < n):
                    continue
                ax, ay = node_xy(i, j)
                bx, by = node_xy(ti, tj)
                eid = f"J{i}_{j}toJ{ti}_{tj}"
                lanes = []
                for k in range(2):
                    off = lane_offset(k)
                    rx, ry = dy * off, -dx * off  # right normal * offset
                    sx, sy = ax + dx * RADIUS + rx, ay + dy * RADIUS + ry
                    ex, ey = bx - dx * RADIUS + rx, by - dy * RADIUS + ry
                    allow = ' allow="bus"' if (k == 0 and dy == 0 and j == 1) else ''
                    lanes.append(
                        f'<lane id="{eid}_{k}" index="{k}" speed="13.89" width="{LANE_W}"{allow} '
                        f'shape="{sx:.2f},{sy:.2f} {ex:.2f},{ey:.2f}"/>'
                    )
                    li = link_count[(ti, tj)]
                    link_count[(ti, tj)] += 1
                    conns.append(
                        f'<connection from="{eid}" to="x" fromLane="{k}" toLane="{k}" tl="J{ti}_{tj}" linkIndex="{li}"/>'
                    )
                edges.append(f'<edge id="{eid}" from="J{i}_{j}" to="J{ti}_{tj}">{"".join(lanes)}</edge>')
    # One corridor per row/column and direction, per lane.
    for line in range(n):
        for sign in (1, -1):
            for axis in ('EW', 'NS'):
                nodes = [(k, line) if axis == 'EW' else (line, k) for k in range(n)]
                if sign < 0:
                    nodes.reverse()
                for k in range(2):
                    corridors.append({'nodes': nodes, 'axis': axis, 'lane': k, 'vehicles': [], 'next_spawn': random.uniform(0, 3)})
    xml = '<net version="1.20">' + ''.join(edges) + ''.join(junctions) + ''.join(conns) + '</net>'
    return xml, corridors


class Model:
    def __init__(self, n: int, seed: int):
        random.seed(seed)
        self.n = n
        self.net_xml, self.corridors = build_net(n)
        self.t = 0.0
        self.counter = 0
        # Axis of each link index per junction, in the order connections were written.
        self.links: dict[tuple[int, int], list[str]] = {(i, j): [] for i in range(n) for j in range(n)}
        for i in range(n):
            for j in range(n):
                for (dx, dy), axis in [((1, 0), 'EW'), ((-1, 0), 'EW'), ((0, 1), 'NS'), ((0, -1), 'NS')]:
                    ti, tj = i + dx, j + dy
                    if 0 <= ti < n and 0 <= tj < n:
                        self.links[(ti, tj)].extend([axis, axis])

    def step(self) -> dict:
        self.t += STEP_S
        vehicles = []
        for c in self.corridors:
            nodes, axis, k = c['nodes'], c['axis'], c['lane']
            length = SPACING * (len(nodes) - 1)
            c['next_spawn'] -= STEP_S
            if c['next_spawn'] <= 0 and (not c['vehicles'] or c['vehicles'][-1]['s'] > 18):
                roll = random.random()
                kind = 'bus' if roll < 0.06 and k == 0 else 'bicycle' if roll < 0.11 and k == 0 else 'passenger'
                vmax, vlen = {'bus': (11.0, 12.0), 'bicycle': (5.5, 1.8), 'passenger': (13.9, 4.6)}[kind]
                self.counter += 1
                c['vehicles'].append({'id': f'veh{self.counter}', 'type': kind, 's': RADIUS + vlen, 'v': vmax * 0.6, 'vmax': vmax, 'len': vlen})
                c['next_spawn'] = random.uniform(1.6, 4.5)
            leader = None
            for veh in c['vehicles']:
                limit = veh['vmax']
                # Next signal ahead (skip the corridor's last node: vehicles leave there).
                for idx in range(1, len(nodes) - 1):
                    stop = idx * SPACING - RADIUS - 0.5
                    if stop < veh['s'] - 0.5:
                        continue
                    aspect = axis_green(*nodes[idx], self.t, axis)
                    if aspect != 'G' and not (aspect == 'y' and stop - veh['s'] < 6):
                        limit = min(limit, math.sqrt(max(0.0, 2 * 4.5 * (stop - veh['s'] - 0.3))))
                    break
                if leader is not None:
                    gap = leader['s'] - leader['len'] - 2.0 - veh['s']
                    limit = min(limit, math.sqrt(max(0.0, 2 * 4.5 * gap)) if gap > 0 else 0.0)
                veh['v'] = max(0.0, min(limit, veh['v'] + 2.6 * STEP_S))
                if veh['v'] < 0.05:
                    veh['v'] = 0.0
                veh['s'] += veh['v'] * STEP_S
                leader = veh
            c['vehicles'] = [v for v in c['vehicles'] if v['s'] < length - RADIUS]
            (ai, aj), (bi, bj) = nodes[0], nodes[-1]
            ax, ay = node_xy(ai, aj)
            bx, by = node_xy(bi, bj)
            dx, dy = (bx - ax) / length, (by - ay) / length
            off = lane_offset(k)
            angle = (math.degrees(math.atan2(dx, dy)) + 360) % 360
            for veh in c['vehicles']:
                seg = min(int(veh['s'] // SPACING), len(nodes) - 2)
                local = veh['s'] - seg * SPACING
                a, b = nodes[seg], nodes[seg + 1]
                on_edge = RADIUS <= local <= SPACING - RADIUS
                road = f'J{a[0]}_{a[1]}toJ{b[0]}_{b[1]}' if on_edge else f':J{b[0]}_{b[1]}'
                vehicles.append({
                    'id': veh['id'], 'typeId': veh['type'],
                    'x': round(ax + dx * veh['s'] + dy * off, 2), 'y': round(ay + dy * veh['s'] - dx * off, 2),
                    'angleDeg': angle, 'speedMps': round(veh['v'], 2), 'roadId': road, 'laneId': f'{road}_{k}',
                    'lanePositionM': round(local, 2),
                })
        lights = [{'id': f'J{i}_{j}', 'phaseIndex': 0, 'phaseName': '',
                   'state': ''.join(axis_green(i, j, self.t, axis) for axis in self.links[(i, j)])}
                  for (i, j) in self.links]
        return {'schemaVersion': 1, 'simTimeMs': round(self.t * 1000), 'vehicles': vehicles, 'trafficLights': lights}


def serve_bridge(port: int, grid: int, ready: threading.Event) -> None:
    import websockets

    async def handler(ws):
        model = Model(grid, seed=42)
        await ws.send(json.dumps({'type': 'scene', 'schemaVersion': 1, 'netXml': model.net_xml}))
        await ws.send(json.dumps({'type': 'status', 'schemaVersion': 1, 'state': 'running', 'simTimeMs': 0, 'beginTimeMs': 0,
                                  'endTimeMs': 600000, 'stepMs': 100, 'speed': 1, 'seed': 42, 'scenarioHash': None, 'error': None}))
        # Pre-roll 30 s so queues exist on first paint, then stream in real time.
        for _ in range(300):
            await ws.send(json.dumps(model.step()))
        while True:
            await ws.send(json.dumps(model.step()))
            await asyncio.sleep(STEP_S)

    async def main():
        async with websockets.serve(handler, '127.0.0.1', port, max_size=None):
            ready.set()
            await asyncio.Future()

    asyncio.run(main())


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--grid', type=int, default=4, help='junctions per side (default 4 = 16 signals)')
    parser.add_argument('--seconds', type=float, default=20)
    parser.add_argument('--min-fps', type=float, default=50)
    parser.add_argument('--bridge-port', type=int, default=8766)
    parser.add_argument('--web-port', type=int, default=4799)
    parser.add_argument('--headed', action='store_true', help='real window (headless may use a software GPU)')
    parser.add_argument('--screenshot', type=Path, help='desktop screenshot path')
    parser.add_argument('--mobile-screenshot', type=Path, help='320 px screenshot path')
    args = parser.parse_args()

    web = Path(__file__).resolve().parent.parent
    ready = threading.Event()
    threading.Thread(target=serve_bridge, args=(args.bridge_port, args.grid, ready), daemon=True).start()
    ready.wait(10)

    out_dir = Path(tempfile.mkdtemp(prefix='sumo-fps-'))
    env = {**os.environ, 'VITE_BRIDGE_URL': f'ws://127.0.0.1:{args.bridge_port}/ws'}
    npx = 'npx.cmd' if os.name == 'nt' else 'npx'
    subprocess.run([npx, 'vite', 'build', '--outDir', str(out_dir), '--emptyOutDir'], cwd=web, env=env, check=True,
                   stdout=subprocess.DEVNULL)
    server = subprocess.Popen([npx, 'vite', 'preview', '--outDir', str(out_dir), '--port', str(args.web_port), '--strictPort',
                               '--host', '127.0.0.1'], cwd=web, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    from playwright.sync_api import sync_playwright

    report: dict = {'grid': args.grid}
    failed = False
    try:
        with sync_playwright() as pw:
            browser = pw.chromium.launch(headless=not args.headed, args=['--ignore-gpu-blocklist', '--enable-gpu-rasterization'])
            page = browser.new_page(viewport={'width': 1440, 'height': 900})
            url = f'http://127.0.0.1:{args.web_port}/?perf'
            for _ in range(50):
                try:
                    page.goto(url)
                    break
                except Exception:
                    time.sleep(0.2)
            page.wait_for_function('window.__sumoScene && window.__sumoScene.vehicles > 0', timeout=30000)
            report['renderer'] = page.evaluate(
                "(() => { const g = document.createElement('canvas').getContext('webgl2');"
                " const e = g && g.getExtension('WEBGL_debug_renderer_info');"
                " return e ? g.getParameter(e.UNMASKED_RENDERER_WEBGL) : 'unknown'; })()")
            time.sleep(4)  # warm-up: shader compiles, first shadow pass
            samples = []
            end = time.time() + args.seconds
            while time.time() < end:
                time.sleep(0.5)
                samples.append(page.evaluate('({...window.__sumoScene})'))
            fps = [s['fps'] for s in samples]
            report.update({
                'fps_median': round(statistics.median(fps), 1),
                'fps_min': round(min(fps), 1),
                'frame_ms_avg': round(statistics.mean(s['frameMs'] for s in samples), 2),
                'draw_calls_max': max(s['drawCalls'] for s in samples),
                'triangles_max': max(s['triangles'] for s in samples),
                'vehicles_max': max(s['vehicles'] for s in samples),
                'quality_final': samples[-1]['quality'],
                'pixel_ratio': samples[-1]['pixelRatio'],
            })
            report['visible_meshes_by_name'] = page.evaluate(
                "(() => { const out = {}; window.__sumoThree.scene.traverseVisible((o) => {"
                " if (o.isMesh) out[o.name || o.type] = (out[o.name || o.type] || 0) + 1; }); return out; })()")
            if args.screenshot:
                page.screenshot(path=str(args.screenshot))
            page.set_viewport_size({'width': 320, 'height': 720})
            time.sleep(1)
            overflow = page.evaluate('document.documentElement.scrollWidth - window.innerWidth')
            report['overflow_320px'] = overflow
            if args.mobile_screenshot:
                page.screenshot(path=str(args.mobile_screenshot))
            browser.close()
    finally:
        # npx.cmd spawns node as a child; terminate() alone leaves the server running on Windows.
        if os.name == 'nt':
            subprocess.run(['taskkill', '/PID', str(server.pid), '/T', '/F'], capture_output=True)
        else:
            server.terminate()
    failed = report.get('fps_median', 0) < args.min_fps or report.get('overflow_320px', 1) > 0
    print(json.dumps(report, indent=2))
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())
