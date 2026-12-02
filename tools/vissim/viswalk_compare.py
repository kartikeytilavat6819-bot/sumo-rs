#!/usr/bin/env python3
"""Pedestrian validation: Viswalk trajectory export vs the Rust social-force frames.

Data sources, in order of preference:

Baseline ("Viswalk" side)
  1. ``--viswalk FILE``: a Viswalk pedestrian record / trajectory export (.csv/.pp/.att/.fzp,
     ``;`` or ``,`` separated, optional ``$PEDESTRIAN:`` header prefix). Columns are found by
     name: time (SIMSEC/t/time), id (NO/id), x (COORDCENTX/x/POSX), y (COORDCENTY/y/POSY), speed
     (SPEED/speed; ``--speed-unit kmh`` for Viswalk's default km/h).
  2. Otherwise the first such file whose name mentions ped/walk under D:\\ptv-re or
     %TEMP%\\opencode (searched a few levels deep).
  3. Otherwise a SYNTHETIC baseline: the corridor scenario below is run through the Python
     mirror of the Rust step with the crate's documented parameters, written out as a
     Viswalk-style CSV and read back. It is not Viswalk output and says so in every table.

Rust side
  1. ``--rust-frames FILE``: PedestrianFrame JSON, one object per line (or one JSON array), in the
     shape of ``PedestrianFrameResponse::to_json`` (docs/engine-api.md, "Pedestrian frame fields").
  2. Otherwise a stdlib mirror of ``pedestrian_scenario::run_scenario`` +
     ``pedestrian_step::step`` (same operation order, same bucket order, same clamp), checked at
     start-up against the exact values asserted in pedestrian_step.rs's unit tests.

Metrics (measurement area ``--area x0,x1,y0,y1``, defaults to the middle third of the corridor)
  density     mean pedestrians inside the area / area (ped/m^2), over frames after warm-up
  speed       mean of the instantaneous speeds of pedestrians inside the area (m/s)
  travel time time from crossing x0 to crossing x1 of the area, per pedestrian (s)
  FD points   per ``--window`` seconds: density, specific flow from crossings of the area's
              mid line (ped/m/s), hydrodynamic flow density*speed, plus the Weidmann (1993)
              speed-density curve (v0 = 1.34 m/s, the crate's desired-speed mean) as a literature
              reference.

Outputs (``--out-dir``): summary.csv, fd_points.csv, travel_times.csv and, when synthetic,
synthetic_viswalk_d<demand>.csv.

Example:
    python tools\\vissim\\viswalk_compare.py
    python tools\\vissim\\viswalk_compare.py --viswalk walk.pp --speed-unit kmh --demand 2 ^
        --rust-frames frames.jsonl --area 10,20,0,3 --corridor-length 30
"""
import argparse
import bisect
import csv
import glob
import json
import math
import os
import random
import statistics
import sys

OC = os.path.join(os.environ.get("TEMP", r"C:\Users\karti\AppData\Local\Temp"), "opencode")
SEARCH_DIRS = [r"D:\ptv-re", OC]
SEARCH_EXT = (".csv", ".pp", ".att", ".fzp")
SEARCH_DEPTH = 4

# --------------------------------------------------------- crate-documented parameters

# pedestrian_validation.rs `STRONG` (= `P` with ap = 10): the set the crate validates as
# collision-free for counter-flow. Field names follow pedestrian.rs (meanings UNPROVEN there).
PARAMS = dict(ap=10.0, bp=0.3, as_=10.0, bs=0.2, lam=0.5)
# pedestrian_validation.rs / pedestrian_step.rs `cfg()`.
CONFIG = dict(dt=0.1, tau=0.5, radius=0.2, cutoff_distance=3.0, max_speed_factor=1.3,
              goal_radius=0.1)
# Weidmann (1993) speed-density relation, the usual Viswalk calibration reference.
WEIDMANN_V0, WEIDMANN_GAMMA, WEIDMANN_RHO_MAX = 1.34, 1.913, 5.4


def desired_speed_from_draw(d):
    """pedestrian_population.rs: `d * 0.7140741917751113 + 1.34` clamped to [0.67, 2.01]."""
    v = d * 0.7140741917751113 + 1.34
    r = 0.67
    if 0.67 <= v:
        r = 2.0100000000000002
        if v <= 2.0100000000000002:
            r = v
    return r


def get_social_force_cutoff(limit, x):
    """pedestrian.rs `get_social_force_cutoff` (decompiled branch order)."""
    d = (limit - x) / (limit * 0.1) if x <= limit else 0.0
    if x <= limit * 0.9:
        return 1.0
    return d


def weidmann_speed(rho):
    if rho <= 0.0:
        return WEIDMANN_V0
    if rho >= WEIDMANN_RHO_MAX:
        return 0.0
    return WEIDMANN_V0 * (1.0 - math.exp(-WEIDMANN_GAMMA * (1.0 / rho - 1.0 / WEIDMANN_RHO_MAX)))


# --------------------------------------------------------- mirror of the Rust step

class Grid:
    """pedestrian_population.rs `GridSpec`."""

    def __init__(self, origin, cell_size, nx, ny):
        self.ox, self.oy = origin
        self.sx, self.sy = cell_size
        self.nx, self.ny = nx, ny

    def cell_of(self, x, y):
        # minpd/maxpd return the second operand when the compare is false; `as i32` truncates.
        fx = (x - self.ox) / self.sx
        fx = fx if fx < self.nx - 1.0 else self.nx - 1.0
        fx = fx if fx > 0.0 else 0.0
        fy = (y - self.oy) / self.sy
        fy = fy if fy < self.ny - 1.0 else self.ny - 1.0
        fy = fy if fy > 0.0 else 0.0
        return int(fx), int(fy)

    def cell_index(self, cell):
        return cell[1] * self.nx + cell[0]


def _unit(ax, ay):
    n = math.sqrt(ax * ax + ay * ay)
    if n > 0.0:
        s = 1.0 / n
        return ax * s, ay * s
    return 0.0, 0.0


def goal_force(px, py, vx, vy, gx, gy, v0, cfg):
    tx, ty = gx - px, gy - py
    d = math.sqrt(tx * tx + ty * ty)
    if d <= cfg["goal_radius"]:
        dx, dy = 0.0, 0.0
    else:
        s = v0 / d
        dx, dy = tx * s, ty * s
    k = 1.0 / cfg["tau"]
    return (dx - vx) * k, (dy - vy) * k


def neighbor_force(pix, piy, pjx, pjy, ex, ey, p, cfg):
    dx, dy = pix - pjx, piy - pjy
    dist = math.sqrt(dx * dx + dy * dy)
    if dist == 0.0:
        return 0.0, 0.0
    s = 1.0 / dist
    nx, ny = dx * s, dy * s
    mag = p["ap"] * math.exp((2.0 * cfg["radius"] - dist) / p["bp"]) * \
        get_social_force_cutoff(cfg["cutoff_distance"], dist)
    cos_phi = -(nx * ex + ny * ey)
    w = p["lam"] + (1.0 - p["lam"]) * (1.0 + cos_phi) * 0.5
    k = mag * w
    return nx * k, ny * k


def wall_force(px, py, wall, p, cfg):
    (ax, ay), (bx, by) = wall
    abx, aby = bx - ax, by - ay
    len2 = abx * abx + aby * aby
    if len2 > 0.0:
        t = ((px - ax) * abx + (py - ay) * aby) / len2
        t = 0.0 if t < 0.0 else (1.0 if t > 1.0 else t)
    else:
        t = 0.0
    dx, dy = px - (ax + abx * t), py - (ay + aby * t)
    dist = math.sqrt(dx * dx + dy * dy)
    if dist == 0.0:
        return 0.0, 0.0
    mag = p["as_"] * math.exp((cfg["radius"] - dist) / p["bs"]) * \
        get_social_force_cutoff(cfg["cutoff_distance"], dist)
    s = 1.0 / dist
    return dx * s * mag, dy * s * mag


class Population:
    """AgentPopulation: agents as dicts, per-cell index buckets (insertion order matters)."""

    def __init__(self, grid):
        self.grid = grid
        self.cells = [[] for _ in range(grid.nx * grid.ny)]
        self.agents = []

    def add_agent(self, agent):
        agent["cell"] = self.grid.cell_of(agent["pos"][0], agent["pos"][1])
        idx = len(self.agents)
        self.cells[self.grid.cell_index(agent["cell"])].append(idx)
        self.agents.append(agent)
        return idx


def step(pop, motion, params, walls, cfg):
    """pedestrian_step.rs `step`: forces from pre-step positions, then semi-implicit Euler."""
    g = pop.grid
    agents = pop.agents
    rx = int(max(math.ceil(cfg["cutoff_distance"] / g.sx), 0))
    ry = int(max(math.ceil(cfg["cutoff_distance"] / g.sy), 0))
    forces = []
    for i, a in enumerate(agents):
        p = params[a["parameters"]]
        vx, vy = motion[i]["vel"]
        gx, gy = motion[i]["goal"]
        px, py = a["pos"]
        ex, ey = _unit(gx - px, gy - py)
        fx, fy = goal_force(px, py, vx, vy, gx, gy, a["desired_speed"], cfg)
        cx, cy = a["cell"]
        # determinism: force sum order = cells row-major, then bucket insertion order (as Rust).
        for iy in range(max(cy - ry, 0), min(cy + ry, g.ny - 1) + 1):
            for ix in range(max(cx - rx, 0), min(cx + rx, g.nx - 1) + 1):
                for j in pop.cells[iy * g.nx + ix]:
                    if j != i:
                        qx, qy = agents[j]["pos"]
                        nfx, nfy = neighbor_force(px, py, qx, qy, ex, ey, p, cfg)
                        fx, fy = fx + nfx, fy + nfy
        for w in walls:
            wfx, wfy = wall_force(px, py, w, p, cfg)
            fx, fy = fx + wfx, fy + wfy
        forces.append((fx, fy))

    dt = cfg["dt"]
    for i, a in enumerate(agents):
        vx, vy = motion[i]["vel"]
        vx, vy = vx + forces[i][0] * dt, vy + forces[i][1] * dt
        vmax = cfg["max_speed_factor"] * a["desired_speed"]
        s = math.sqrt(vx * vx + vy * vy)
        if s > vmax:
            k = vmax / s
            vx, vy = vx * k, vy * k
        motion[i]["vel"] = (vx, vy)
        a["pos"] = (a["pos"][0] + vx * dt, a["pos"][1] + vy * dt)
        old = a["cell"]
        new = g.cell_of(a["pos"][0], a["pos"][1])
        if new != old:
            a["cell"] = new
            bucket = pop.cells[g.cell_index(old)]
            bucket[:] = [k for k in bucket if k != i]
            pop.cells[g.cell_index(new)].append(i)


def run_scenario(grid, params, walls, cfg, spawns, steps):
    """pedestrian_scenario.rs `run_scenario`; returns PedestrianFrame dicts."""
    # determinism: stable sort, ties spawn in input order (Rust uses a stable sort too).
    pending = sorted(spawns, key=lambda s: s["time"])
    pop = Population(grid)
    motion = []
    t = 0.0
    k = 0
    frames = []
    for _ in range(steps):
        while k < len(pending) and pending[k]["time"] <= t:
            s = pending[k]
            pop.add_agent(dict(s["agent"]))
            motion.append(dict(s["motion"]))
            k += 1
        step(pop, motion, params, walls, cfg)
        t += cfg["dt"]
        frames.append({
            "time": t,
            "ids": [a["id"] for a in pop.agents],
            "positions": [a["pos"] for a in pop.agents],
            "speeds": [math.sqrt(m["vel"][0] * m["vel"][0] + m["vel"][1] * m["vel"][1])
                       for m in motion],
            "goals": [m["goal"] for m in motion],
        })
    return frames


def mirror_selfcheck():
    """Exact values asserted in pedestrian_step.rs tests (P = ap 2, dt 0.1)."""
    p = [dict(ap=2.0, bp=0.3, as_=10.0, bs=0.2, lam=0.5)]
    cfg = dict(CONFIG, dt=0.1)
    grid = Grid((-10.0, -10.0), (2.0, 2.0), 10, 10)

    def agent(pos):
        return {"pos": pos, "desired_speed": 1.34, "parameters": 0, "id": 0}

    pop = Population(grid)
    pop.add_agent(agent((0.0, 0.0)))
    m = [{"vel": (0.0, 0.0), "goal": (10.0, 0.0)}]
    step(pop, m, p, [], cfg)
    v = (10.0 * (1.34 / 10.0) - 0.0) * (1.0 / 0.5) * 0.1
    ok = m[0]["vel"] == (v, 0.0) and pop.agents[0]["pos"] == (v * 0.1, 0.0)

    pop = Population(grid)
    pop.add_agent(agent((-0.5, 0.0)))
    pop.add_agent(agent((0.5, 0.0)))
    m = [{"vel": (0.0, 0.0), "goal": (-0.5, 0.0)}, {"vel": (0.0, 0.0), "goal": (0.5, 0.0)}]
    step(pop, m, p, [], cfg)
    f = 2.0 * math.exp((0.4 - 1.0) / 0.3) * 1.0 * 0.75
    ok = ok and m[0]["vel"] == (-(f * 0.1), 0.0)

    pop = Population(grid)
    pop.add_agent(agent((0.0, 0.5)))
    m = [{"vel": (0.0, 0.0), "goal": (0.0, 0.5)}]
    step(pop, m, p, [((-5.0, 0.0), (5.0, 0.0))], cfg)
    ok = ok and m[0]["vel"] == (0.0, 10.0 * math.exp((0.2 - 0.5) / 0.2) * 1.0 * 0.1)

    pop = Population(grid)
    pop.add_agent(agent((-0.01, 0.0)))
    m = [{"vel": (0.0, 0.0), "goal": (10.0, 0.0)}]
    ok = ok and pop.agents[0]["cell"] == (4, 5)
    step(pop, m, p, [], cfg)
    ok = ok and pop.agents[0]["cell"] == (5, 5) and pop.cells[grid.cell_index((4, 5))] == [] \
        and pop.cells[grid.cell_index((5, 5))] == [0]
    return ok


# --------------------------------------------------------- corridor scenario

def corridor_scenario(demand, length, width, duration, cfg, seed):
    """Uni-directional corridor: walls along y=0 and y=width, agents enter at x=0.5 with a
    constant headway 1/demand (ped/s), at a seeded random lateral position, desired speed from
    `desired_speed_from_draw` of a seeded standard-normal draw (crate: draw distribution
    UNPROVEN). Goals lie far beyond the exit so nobody stops inside the corridor (run_scenario
    never removes agents)."""
    rng = random.Random(seed * 1000003 + int(round(demand * 1000)))
    steps = int(round(duration / cfg["dt"]))
    margin = 0.4
    spawns = []
    t, k = 0.0, 0
    while t < duration:
        y = margin + rng.random() * (width - 2.0 * margin)
        v0 = desired_speed_from_draw(rng.gauss(0.0, 1.0))
        spawns.append({
            "time": t,
            "agent": {"pos": (0.5, y), "desired_speed": v0, "parameters": 0, "id": k},
            "motion": {"vel": (0.0, 0.0), "goal": (length + 1000.0, y)},
        })
        k += 1
        t = k / demand
    reach = length + 2.01 * duration + 10.0
    grid = Grid((-2.0, -2.0), (2.0, 2.0), int(math.ceil((reach + 2.0) / 2.0)),
                int(math.ceil((width + 4.0) / 2.0)))
    walls = [((0.0, 0.0), (length, 0.0)), ((0.0, width), (length, width))]
    return grid, [dict(PARAMS)], walls, spawns, steps


# --------------------------------------------------------- loading

def frames_to_run(frames):
    """PedestrianFrame dicts -> [(t, [(id, x, y, speed)])]."""
    run = []
    for f in frames:
        rows = [(int(i), float(p[0]), float(p[1]), float(s))
                for i, p, s in zip(f["ids"], f["positions"], f["speeds"])]
        run.append((float(f["time"]), rows))
    return run


def load_rust_frames(path):
    with open(path, encoding="utf-8") as fh:
        text = fh.read().strip()
    if text.startswith("["):
        frames = json.loads(text)
    else:
        frames = [json.loads(line) for line in text.splitlines() if line.strip()]
    for f in frames:  # to_json writes null for NaN/inf
        f["speeds"] = [float("nan") if s is None else s for s in f["speeds"]]
        f["positions"] = [[float("nan") if c is None else c for c in p] for p in f["positions"]]
    return frames_to_run(frames)


ALIASES = {
    "t": ("SIMSEC", "SIMTIME", "T", "TIME", "SIM_TIME", "SECOND"),
    "id": ("NO", "ID", "PED", "PEDESTRIAN", "PEDNO", "NUMBER"),
    "x": ("COORDCENTX", "X", "POSX", "COORDX", "POS_X", "WORLDX"),
    "y": ("COORDCENTY", "Y", "POSY", "COORDY", "POS_Y", "WORLDY"),
    "speed": ("SPEED", "V", "VEL", "SPEED_MS", "SPEEDMS"),
}


def load_viswalk(path, speed_unit):
    """Viswalk-style trajectory table -> run. Lines before the header ('*', '$VISION', blank)
    are skipped; a '$PEDESTRIAN:' prefix on the header is stripped."""
    with open(path, encoding="utf-8-sig", errors="replace") as fh:
        lines = [ln.rstrip("\r\n") for ln in fh]
    header_i = None
    for i, ln in enumerate(lines):
        if not ln.strip() or ln.startswith("*") or ln.upper().startswith("$VISION"):
            continue
        header_i = i
        break
    if header_i is None:
        raise ValueError(f"{path}: no header line")
    header = lines[header_i]
    delim = ";" if header.count(";") >= header.count(",") else ","
    if ":" in header.split(delim)[0] and header.startswith("$"):
        header = header.split(":", 1)[1]
    names = [h.strip().upper() for h in header.split(delim)]
    col = {}
    for key, al in ALIASES.items():
        for a in al:
            if a in names:
                col[key] = names.index(a)
                break
    missing = [k for k in ("t", "id", "x", "y") if k not in col]
    if missing:
        raise ValueError(f"{path}: missing columns {missing} in header {names}")
    scale = 1.0 / 3.6 if speed_unit == "kmh" else 1.0
    by_t = {}
    for row in csv.reader(lines[header_i + 1:], delimiter=delim):
        if not row or row[0].startswith("*"):
            continue
        try:
            t = round(float(row[col["t"]]), 6)
            rec = [int(float(row[col["id"]])), float(row[col["x"]]), float(row[col["y"]]),
                   float(row[col["speed"]]) * scale if "speed" in col else float("nan")]
        except (ValueError, IndexError):
            continue
        by_t.setdefault(t, []).append(rec)
    run = [(t, by_t[t]) for t in sorted(by_t)]
    if "speed" not in col:  # finite differences between consecutive records of one pedestrian
        last = {}
        for t, rows in run:
            for r in rows:
                if r[0] in last:
                    t0, x0, y0 = last[r[0]]
                    r[3] = math.hypot(r[1] - x0, r[2] - y0) / (t - t0) if t > t0 else 0.0
                else:
                    r[3] = 0.0
                last[r[0]] = (t, r[1], r[2])
    return [(t, [tuple(r) for r in rows]) for t, rows in run]


def write_viswalk_csv(path, run, demand):
    with open(path, "w", newline="", encoding="utf-8") as fh:
        fh.write("* SYNTHETIC baseline: NOT Viswalk output. Python mirror of the Rust "
                 f"social-force step, crate-documented parameters, demand {demand} ped/s\n")
        w = csv.writer(fh, delimiter=";")
        w.writerow(["$PEDESTRIAN:SIMSEC", "NO", "COORDCENTX", "COORDCENTY", "SPEED"])
        for t, rows in run:
            for pid, x, y, s in rows:
                w.writerow([f"{t:.2f}", pid, f"{x:.4f}", f"{y:.4f}", f"{s:.4f}"])


def find_viswalk_exports():
    found = []
    for root in SEARCH_DIRS:
        if not os.path.isdir(root):
            continue
        for depth in range(SEARCH_DEPTH + 1):
            pattern = os.path.join(root, *(["*"] * depth), "*")
            for p in glob.glob(pattern):
                name = os.path.basename(p).lower()
                if os.path.isfile(p) and name.endswith(SEARCH_EXT) and \
                        ("ped" in name or "walk" in name) and not is_synthetic(p):
                    found.append(p)
    return sorted(set(found))


def is_synthetic(path):
    """Our generated baselines start with '* SYNTHETIC'; never mistake them for Viswalk data."""
    try:
        with open(path, encoding="utf-8-sig", errors="replace") as fh:
            return fh.readline().startswith("* SYNTHETIC")
    except OSError:
        return True


# --------------------------------------------------------- metrics

def compute_metrics(run, area, width, warmup, window):
    x0, x1, y0, y1 = area
    a_m2 = (x1 - x0) * (y1 - y0)
    xm = 0.5 * (x0 + x1)
    if not run:
        return None
    dens, spd = [], []
    prev_x = {}
    cross0, cross1 = {}, {}
    mid_cross = []  # times of mid-line crossings after warm-up
    windows = {}
    for t, rows in run:
        n_in, s_in = 0, []
        for pid, x, y, s in rows:
            px = prev_x.get(pid)
            if px is not None:
                if px < x0 <= x and pid not in cross0:
                    cross0[pid] = t
                if px < x1 <= x and pid not in cross1:
                    cross1[pid] = t
                if px < xm <= x and t > warmup:
                    mid_cross.append(t)
            prev_x[pid] = x
            if x0 <= x < x1 and y0 <= y <= y1:
                n_in += 1
                if not math.isnan(s):
                    s_in.append(s)
        if t <= warmup:
            continue
        rho = n_in / a_m2
        dens.append(rho)
        spd.extend(s_in)
        wk = int((t - warmup - 1e-9) // window)
        w = windows.setdefault(wk, {"rho": [], "spd": []})
        w["rho"].append(rho)
        w["spd"].extend(s_in)
    tts = sorted(cross1[p] - cross0[p] for p in cross1 if p in cross0 and cross0[p] > warmup)
    t_end = run[-1][0]
    span = t_end - warmup
    out = {
        "density": statistics.fmean(dens) if dens else float("nan"),
        "speed": statistics.fmean(spd) if spd else float("nan"),
        "flow_line": len(mid_cross) / span / (y1 - y0) if span > 0 else float("nan"),
        "tt_mean": statistics.fmean(tts) if tts else float("nan"),
        "tt_p85": tts[min(len(tts) - 1, int(math.ceil(0.85 * len(tts))) - 1)] if tts else float("nan"),
        "tt_n": len(tts),
        "tts": tts,
        "fd": [],
    }
    out["flow_hydro"] = out["density"] * out["speed"]
    mid_cross.sort()
    for wk in sorted(windows):
        ws, we = warmup + wk * window, warmup + (wk + 1) * window
        if we > t_end + 1e-9:
            break  # partial window
        w = windows[wk]
        rho = statistics.fmean(w["rho"])
        v = statistics.fmean(w["spd"]) if w["spd"] else float("nan")
        n_cross = bisect.bisect_right(mid_cross, we) - bisect.bisect_right(mid_cross, ws)
        out["fd"].append({"t0": ws, "density": rho, "speed": v,
                          "flow_line": n_cross / window / (y1 - y0),
                          "flow_hydro": rho * v if not math.isnan(v) else float("nan")})
    return out


# --------------------------------------------------------- reporting

def fmt(v, nd=3):
    if v is None or (isinstance(v, float) and math.isnan(v)):
        return "-"
    return f"{v:.{nd}f}" if isinstance(v, float) else str(v)


def rel(a, b):
    if a is None or b is None or math.isnan(a) or math.isnan(b) or a == 0:
        return float("nan")
    return 100.0 * (b - a) / a


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--viswalk", help="Viswalk trajectory export (skips the search)")
    ap.add_argument("--speed-unit", choices=("ms", "kmh"), default="ms",
                    help="unit of the Viswalk SPEED column (Viswalk default is km/h)")
    ap.add_argument("--rust-frames", help="PedestrianFrame JSONL from the Rust runtime")
    ap.add_argument("--demand", default="0.5,1,2,3,4",
                    help="ped/s entering the corridor; comma list (one value with real data)")
    ap.add_argument("--corridor-length", type=float, default=30.0)
    ap.add_argument("--corridor-width", type=float, default=3.0)
    ap.add_argument("--area", help="x0,x1,y0,y1 of the measurement area (m)")
    ap.add_argument("--duration", type=float, default=40.0, help="s simulated per demand")
    ap.add_argument("--warmup", type=float, default=15.0, help="s ignored at the start")
    ap.add_argument("--window", type=float, default=5.0, help="s per FD point")
    ap.add_argument("--dt", type=float, default=CONFIG["dt"])
    ap.add_argument("--seed", type=int, default=42)
    ap.add_argument("--no-search", action="store_true", help="don't look for exports on disk")
    ap.add_argument("--out-dir", default=os.path.join(OC, "viswalk_compare"))
    args = ap.parse_args()

    cfg = dict(CONFIG, dt=args.dt)
    L, W = args.corridor_length, args.corridor_width
    area = tuple(float(v) for v in args.area.split(",")) if args.area else \
        (L / 3.0, 2.0 * L / 3.0, 0.0, W)
    demands = [float(d) for d in args.demand.split(",") if d.strip()]
    os.makedirs(args.out_dir, exist_ok=True)

    mirror_ok = mirror_selfcheck()
    print(f"Python mirror vs pedestrian_step.rs test values: {'exact match' if mirror_ok else 'MISMATCH'}")
    if not mirror_ok:
        print("warning: the mirror no longer reproduces the Rust unit-test values", file=sys.stderr)

    viswalk = args.viswalk
    if not viswalk and not args.no_search:
        found = find_viswalk_exports()
        print(f"searched {', '.join(SEARCH_DIRS)} for pedestrian/walk exports: "
              f"{len(found)} found" + (f" -> using {found[0]}" if found else ""))
        if found:
            viswalk = found[0]
    if viswalk and len(demands) != 1:
        demands = demands[:1]
        print(f"real export: comparing against the Rust side at demand {demands[0]} ped/s only")
    if args.rust_frames and len(demands) != 1:
        demands = demands[:1]

    base_label = f"viswalk:{os.path.basename(viswalk)}" if viswalk else "SYNTHETIC(mirror)"
    rust_label = f"rust-frames:{os.path.basename(args.rust_frames)}" if args.rust_frames \
        else "rust-semantics(py mirror)"
    print(f"baseline   : {base_label}")
    print(f"rust side  : {rust_label}")
    print(f"area       : x {area[0]:g}..{area[1]:g}, y {area[2]:g}..{area[3]:g} m "
          f"({(area[1] - area[0]) * (area[3] - area[2]):g} m^2); warm-up {args.warmup:g} s, "
          f"window {args.window:g} s, dt {cfg['dt']:g} s")
    print(f"params     : {PARAMS} tau={cfg['tau']} r={cfg['radius']} cutoff={cfg['cutoff_distance']} "
          f"vmax={cfg['max_speed_factor']}*v0")
    synthetic = viswalk is None
    if synthetic:
        print("NOTE: no Viswalk export on disk. The baseline is SYNTHETIC, generated by the same "
              "Python mirror as the Rust side and read back from a 4-decimal CSV; deltas measure "
              "export rounding, not model error. Weidmann columns are the only external reference.")

    summary, fd_rows, tt_rows = [], [], []
    for demand in demands:
        grid, params, walls, spawns, steps = corridor_scenario(
            demand, L, W, args.duration, cfg, args.seed)
        mirror_run = None
        if args.rust_frames:
            rust_run = load_rust_frames(args.rust_frames)
        else:
            mirror_run = frames_to_run(run_scenario(grid, params, walls, cfg, spawns, steps))
            rust_run = mirror_run
        if synthetic:
            base_csv = os.path.join(args.out_dir, f"synthetic_viswalk_d{demand:g}.csv")
            if mirror_run is None:
                mirror_run = frames_to_run(run_scenario(grid, params, walls, cfg, spawns, steps))
            write_viswalk_csv(base_csv, mirror_run, demand)
            base_run = load_viswalk(base_csv, "ms")
        else:
            base_run = load_viswalk(viswalk, args.speed_unit)

        mb = compute_metrics(base_run, area, W, args.warmup, args.window)
        mr = compute_metrics(rust_run, area, W, args.warmup, args.window)
        for key, unit in (("density", "ped/m2"), ("speed", "m/s"), ("flow_line", "ped/m/s"),
                          ("flow_hydro", "ped/m/s"), ("tt_mean", "s"), ("tt_p85", "s"),
                          ("tt_n", "ped")):
            b, r = mb[key], mr[key]
            b = float(b)
            r = float(r)
            summary.append({"demand": demand, "metric": key, "unit": unit, "baseline": b,
                            "rust": r, "delta": r - b, "rel_pct": rel(b, r),
                            "baseline_source": base_label, "rust_source": rust_label})
        w_rust = weidmann_speed(mr["density"]) if not math.isnan(mr["density"]) else float("nan")
        summary.append({"demand": demand, "metric": "weidmann_speed_at_rust_density",
                        "unit": "m/s", "baseline": w_rust, "rust": mr["speed"],
                        "delta": mr["speed"] - w_rust, "rel_pct": rel(w_rust, mr["speed"]),
                        "baseline_source": "Weidmann(1993) analytic", "rust_source": rust_label})
        for src, m in (("baseline", mb), ("rust", mr)):
            for p in m["fd"]:
                fd_rows.append({"source": src, "demand": demand, **p,
                                "weidmann_speed": weidmann_speed(p["density"]),
                                "weidmann_flow": p["density"] * weidmann_speed(p["density"])})
            for tt in m["tts"]:
                tt_rows.append({"source": src, "demand": demand, "travel_time": tt})

    # ---- print
    print()
    hdr = f"{'demand':>6} {'metric':<31} {'unit':<8} {'baseline':>10} {'rust':>10} {'delta':>10} {'rel%':>8}"
    print(hdr)
    print("-" * len(hdr))
    for r in summary:
        print(f"{r['demand']:>6g} {r['metric']:<31} {r['unit']:<8} {fmt(r['baseline']):>10} "
              f"{fmt(r['rust']):>10} {fmt(r['delta'], 4):>10} {fmt(r['rel_pct'], 2):>8}")
    print()
    print("Fundamental diagram (per window, rust side; baseline in fd_points.csv)")
    hdr = f"{'demand':>6} {'t0':>6} {'rho':>7} {'v':>7} {'q_line':>7} {'q=rho*v':>8} {'v_Weid':>7}"
    print(hdr)
    print("-" * len(hdr))
    for p in fd_rows:
        if p["source"] != "rust":
            continue
        print(f"{p['demand']:>6g} {p['t0']:>6g} {fmt(p['density']):>7} {fmt(p['speed']):>7} "
              f"{fmt(p['flow_line']):>7} {fmt(p['flow_hydro']):>8} {fmt(p['weidmann_speed']):>7}")

    # ---- write
    def dump(name, rows):
        path = os.path.join(args.out_dir, name)
        with open(path, "w", newline="", encoding="utf-8") as fh:
            if rows:
                w = csv.DictWriter(fh, fieldnames=list(rows[0].keys()))
                w.writeheader()
                w.writerows(rows)
        return path

    print()
    for name, rows in (("summary.csv", summary), ("fd_points.csv", fd_rows),
                       ("travel_times.csv", tt_rows)):
        print(f"wrote {dump(name, rows)} ({len(rows)} rows)")
    if synthetic:
        print(f"wrote synthetic baselines to {args.out_dir} (synthetic_viswalk_d*.csv)")
    return 0 if mirror_ok else 1


if __name__ == "__main__":
    sys.exit(main())
