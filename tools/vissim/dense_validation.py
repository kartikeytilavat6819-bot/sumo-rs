#!/usr/bin/env python3
"""Dense-scenario validation of the Rust SUMO engine against the VISSIM reference.

Runs the Rust ``sumo`` on the Project1 network with every flow multiplied by
``--demand-scale``, then compares its FCD output with the VISSIM trajectory
export (``vissim_ref_60_nosig.csv``) per link and for the whole network:

  * GEH on link flows (veh/h, from distinct vehicles seen on the link)
  * RMSE and MAPE of the time-binned mean link speed (km/h)
  * mean link travel time of complete traversals and its error (%)
  * queue length (m) and queued vehicles (speed below ``--queue-speed``)
  * network: GEH on total flow, share of links with GEH < 5, RMSE/MAPE of
    link flows, speeds and max queues, vehicle-hours / mean trip time error.

VISSIM export units are imperial (Pos in ft, Speed in mph); everything is
converted to metres, seconds and km/h. Its ``No`` column is a per-step list
index, not a stable vehicle id, so vehicles are re-identified by trajectory
continuity (see ``track_vissim``). VISSIM connectors (link >= 10000)
and SUMO internal edges (``:...``) are pooled as the ``connectors`` link.

Usage:
  python tools/vissim/dense_validation.py                      # scale 1.0
  python tools/vissim/dense_validation.py --demand-scale 2.5 --out dense_x2_5.csv
  python tools/vissim/dense_validation.py --sumo-fcd fcd.xml   # skip the run
"""

import argparse
import collections
import csv
import math
import os
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

TEMP = r"C:\Users\karti\AppData\Local\Temp\opencode"
DEFAULT_VISSIM_CSV = os.path.join(TEMP, "vissim_ref_60_nosig.csv")
DEFAULT_SCENARIO_DIR = os.path.join(TEMP, "project1_sumo")
DEFAULT_SUMO = r"C:\Users\karti\sumo-rs-target\debug\sumo.exe"
DEFAULT_NET = "Project1.net.xml"
DEFAULT_ROUTES = "Project1_cal2_best.rou.xml"

FT_TO_M = 0.3048
MPH_TO_MPS = 0.44704
MPS_TO_KMH = 3.6
CONNECTORS = "connectors"
VISSIM_CONNECTOR_BASE = 10000
# Extra slack (m) when deciding that a vehicle is at a link boundary. Covers the
# SUMO "base" depart position (vehicle length + 0.1 m = 5.1 m in Project1).
BOUNDARY_SLACK_M = 7.0


# ---------------------------------------------------------------------------
# Scenario preparation and run
# ---------------------------------------------------------------------------

def scale_routes(src, dst, factor):
    """Write ``src`` to ``dst`` with every <flow> demand multiplied by ``factor``."""
    tree = ET.parse(src)
    root = tree.getroot()
    scaled = 0
    for flow in root.iter("flow"):
        if flow.get("vehsPerHour") is not None:
            flow.set("vehsPerHour", repr(float(flow.get("vehsPerHour")) * factor))
        elif flow.get("perHour") is not None:
            flow.set("perHour", repr(float(flow.get("perHour")) * factor))
        elif flow.get("period") is not None:
            period = flow.get("period")
            if re.fullmatch(r"[0-9.eE+-]+", period):
                flow.set("period", repr(float(period) / factor))
            else:  # e.g. "exp(0.1)": the rate is the argument
                m = re.fullmatch(r"exp\(([0-9.eE+-]+)\)", period)
                if not m:
                    raise SystemExit(f"cannot scale flow period {period!r}")
                flow.set("period", f"exp({float(m.group(1)) * factor!r})")
        elif flow.get("probability") is not None:
            p = float(flow.get("probability")) * factor
            if p > 1.0:
                print(f"warning: flow {flow.get('id')} probability capped at 1.0", file=sys.stderr)
            flow.set("probability", repr(min(p, 1.0)))
        elif flow.get("number") is not None:
            flow.set("number", str(int(round(int(flow.get("number")) * factor))))
        else:
            continue
        scaled += 1
    if scaled == 0:
        raise SystemExit(f"no <flow> demand found in {src}")
    tree.write(dst, encoding="UTF-8", xml_declaration=True)
    return scaled


def write_config(path, net, routes, fcd, args):
    cfg = f"""<?xml version="1.0" encoding="UTF-8"?>
<configuration>
    <input>
        <net-file value="{net}"/>
        <route-files value="{routes}"/>
    </input>
    <time>
        <begin value="{args.begin!r}"/>
        <end value="{args.end!r}"/>
        <step-length value="{args.step_length!r}"/>
    </time>
    <output>
        <fcd-output value="{fcd}"/>
    </output>
    <random_number>
        <seed value="{args.seed}"/>
    </random_number>
</configuration>
"""
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(cfg)


def run_sumo(args, work_dir):
    os.makedirs(work_dir, exist_ok=True)
    tag = f"x{args.demand_scale:g}".replace(".", "_")
    routes = os.path.join(work_dir, f"dense_{tag}.rou.xml")
    cfg = os.path.join(work_dir, f"dense_{tag}.sumocfg")
    fcd = os.path.join(work_dir, f"dense_{tag}_fcd.xml")
    n = scale_routes(args.routes, routes, args.demand_scale)
    write_config(cfg, os.path.abspath(args.net), os.path.abspath(routes), os.path.abspath(fcd), args)
    if os.path.exists(fcd):
        os.remove(fcd)
    print(f"scaled {n} flows by {args.demand_scale:g} -> {routes}")
    proc = subprocess.run(
        [args.sumo, "-c", cfg, "--no-step-log"],
        capture_output=True,
        text=True,
        cwd=work_dir,
    )
    log = proc.stdout + proc.stderr
    with open(os.path.join(work_dir, f"dense_{tag}.log"), "w", encoding="utf-8") as fh:
        fh.write(log)
    if proc.returncode != 0 or not os.path.exists(fcd):
        sys.stderr.write(log)
        raise SystemExit(f"sumo failed (exit {proc.returncode})")
    return fcd, log


def count_warnings(log):
    return {
        "teleports": len(re.findall(r"Teleporting vehicle", log)),
        "collisions": len(re.findall(r"collision", log, re.IGNORECASE)),
        "emergency_braking": len(re.findall(r"emergency braking", log, re.IGNORECASE)),
    }


# ---------------------------------------------------------------------------
# Loading trajectories: records are (t, vehicle, link, pos_m, speed_mps)
# ---------------------------------------------------------------------------

def link_key_vissim(link):
    try:
        if int(link) >= VISSIM_CONNECTOR_BASE:
            return CONNECTORS
    except ValueError:
        pass
    return link


def link_key_sumo(lane):
    # c<from>_<to> edges are the VISSIM connectors of a split passive node (build_scenario.split_passive_nodes)
    if lane.startswith(":") or re.match(r"c\d+_\d+_\d+$", lane):
        return CONNECTORS
    return lane.rsplit("_", 1)[0]


def track_vissim(rows, dt):
    """Re-identify VISSIM vehicles by trajectory continuity.

    ``No`` in the export is a per-step list index that shifts when vehicles
    leave, so it cannot be used as an id. Pass 1 learns the link successor
    graph from clean slot transitions (old position at the link end, new one
    at the next link's start, same type). Pass 2 matches every row of a step
    to a vehicle of the previous step, greedily by cost: same link and the
    position predicted from speed, or a known successor link entered near its
    start; type must match and speed may change by at most ``max_dv`` per step.
    Unmatched rows start new vehicles.
    """
    max_dv = 15.0 * dt  # m/s per step: beyond any VISSIM acceleration / deceleration
    link_end = collections.defaultdict(float)
    for r in rows:
        link_end[r["Link"]] = max(link_end[r["Link"]], r["pos"])

    def reach(a, b):
        return max(a["speed"], b["speed"]) * dt + BOUNDARY_SLACK_M

    successors = set()
    by_slot = collections.defaultdict(list)
    for r in rows:
        by_slot[r["No"]].append(r)
    for seq in by_slot.values():
        seq.sort(key=lambda r: r["t"])
        for a, b in zip(seq, seq[1:]):
            if (
                b["t"] - a["t"] < 1.5 * dt
                and a["Link"] != b["Link"]
                and a["VehType"] == b["VehType"]
                and b["pos"] <= reach(a, b)
                and a["pos"] >= link_end[a["Link"]] - reach(a, b)
            ):
                successors.add((a["Link"], b["Link"]))

    by_time = collections.defaultdict(list)
    for r in rows:
        by_time[r["t"]].append(r)
    records = []
    active = []  # (row, vehicle id) of the previous step
    prev_t = None
    serial = 0
    for t in sorted(by_time):
        cur = by_time[t]
        if prev_t is None or t - prev_t > 1.5 * dt:
            active = []
        candidates = []
        for i, a in enumerate(active):
            pa = a[0]
            for j, b in enumerate(cur):
                if pa["VehType"] != b["VehType"] or abs(pa["speed"] - b["speed"]) > max_dv:
                    continue
                if pa["Link"] == b["Link"]:
                    cost = abs(b["pos"] - (pa["pos"] + pa["speed"] * dt))
                    if cost > 1.0 or b["pos"] < pa["pos"] - 0.3:
                        continue
                elif (pa["Link"], b["Link"]) in successors and b["pos"] <= reach(pa, b):
                    cost = b["pos"] + max(0.0, link_end[pa["Link"]] - pa["pos"])
                else:
                    continue
                candidates.append((cost, i, j))
        candidates.sort()
        ids = [None] * len(cur)
        used = set()
        for cost, i, j in candidates:
            if i in used or ids[j] is not None:
                continue
            used.add(i)
            ids[j] = active[i][1]
        for j, b in enumerate(cur):
            if ids[j] is None:
                serial += 1
                ids[j] = f"v{serial}"
            records.append((t, ids[j], link_key_vissim(b["Link"]), b["pos"], b["speed"]))
        active = list(zip(cur, ids))
        prev_t = t
    return records


def load_vissim(path):
    rows = []
    with open(path, encoding="utf-8") as fh:
        for r in csv.DictReader(fh):
            rows.append(
                {
                    "t": round(float(r["t"]), 3),
                    "No": r["No"],
                    "Link": r["Link"],
                    "VehType": r["VehType"],
                    "pos": float(r["Pos"]) * FT_TO_M,
                    "speed": float(r["Speed"]) * MPH_TO_MPS,
                }
            )
    dt = detect_step([r["t"] for r in rows])
    lengths = collections.defaultdict(float)
    for r in rows:
        key = link_key_vissim(r["Link"])
        if key != CONNECTORS:
            lengths[key] = max(lengths[key], r["pos"])
    return track_vissim(rows, dt), dt, dict(lengths)


def load_sumo(path):
    records = []
    t = None
    for event, el in ET.iterparse(path, events=("start", "end")):
        if event == "start" and el.tag == "timestep":
            t = round(float(el.get("time")), 3)
        elif event == "end" and el.tag == "vehicle":
            lane = el.get("lane")
            if lane is not None:  # persons / vehicles off-lane carry no lane
                records.append((t, el.get("id"), link_key_sumo(lane), float(el.get("pos")), float(el.get("speed"))))
            el.clear()
        elif event == "end" and el.tag == "timestep":
            el.clear()
    return records, detect_step([r[0] for r in records])


def load_net_lengths(path):
    lengths = {}
    for edge in ET.parse(path).getroot().iter("edge"):
        if edge.get("function") == "internal" or edge.get("id", "").startswith(":"):
            continue
        lanes = edge.findall("lane")
        if lanes:
            lengths[edge.get("id")] = max(float(l.get("length")) for l in lanes)
    return lengths


def detect_step(times):
    ts = sorted(set(times))
    diffs = sorted(round(b - a, 6) for a, b in zip(ts, ts[1:]))
    return diffs[len(diffs) // 2] if diffs else 1.0


# ---------------------------------------------------------------------------
# Metrics
# ---------------------------------------------------------------------------

def mean(xs):
    return sum(xs) / len(xs) if xs else float("nan")


def geh(model, ref):
    if model + ref == 0:
        return 0.0
    return math.sqrt(2.0 * (model - ref) ** 2 / (model + ref))


def rmse(pairs):
    return math.sqrt(sum((m - r) ** 2 for m, r in pairs) / len(pairs)) if pairs else float("nan")


def mape(pairs, floor=0.0):
    """Mean absolute percentage error relative to the reference.

    References with ``abs(r) <= floor`` are skipped (near-zero speeds of stopped
    vehicles would otherwise dominate the mean).
    """
    terms = [abs(m - r) / abs(r) for m, r in pairs if abs(r) > floor]
    return 100.0 * sum(terms) / len(terms) if terms else float("nan")


def pct_err(model, ref):
    if ref == 0 or math.isnan(ref) or math.isnan(model):
        return float("nan")
    return 100.0 * (model - ref) / ref


def analyse(records, dt, lengths, t0, t1, bin_s, queue_mps):
    """Per-link and network statistics of one source within [t0, t1]."""
    records = [r for r in records if t0 - 1e-9 <= r[0] <= t1 + 1e-9]
    t_last = max((r[0] for r in records), default=t1)
    links = collections.defaultdict(lambda: {"veh": set(), "bins": collections.defaultdict(list)})
    tracks = collections.defaultdict(list)
    per_step = collections.defaultdict(lambda: collections.defaultdict(list))
    for t, vid, link, pos, speed in records:
        L = links[link]
        L["veh"].add(vid)
        L["bins"][int((t - t0) // bin_s)].append(speed * MPS_TO_KMH)
        tracks[vid].append((t, link, pos, speed))
        per_step[link][t].append((pos, speed))

    # Link travel times of complete traversals: entered at the link start and
    # later seen elsewhere or gone before the end of the data (arrived).
    tts = collections.defaultdict(list)
    trips = []
    for vid, tr in tracks.items():
        tr.sort()
        segments = []
        for t, link, pos, speed in tr:
            if not segments or segments[-1][0] != link:
                segments.append([link, t, t, pos, speed])
            else:
                segments[-1][2] = t
        left_network = tr[-1][0] < t_last - 1.5 * dt
        for i, (link, ta, tb, pos0, v0) in enumerate(segments):
            if link == CONNECTORS and i == 0:
                continue
            entered = pos0 <= v0 * dt + BOUNDARY_SLACK_M
            exited = i + 1 < len(segments) or left_network
            if entered and exited:
                tts[link].append(tb - ta + dt)
        first = segments[0]
        if first[3] <= first[4] * dt + BOUNDARY_SLACK_M and left_network:
            trips.append(tr[-1][0] - tr[0][0] + dt)

    out = {}
    for link, L in links.items():
        length = lengths.get(link)
        qlens, qveh = [], []
        for t, vehicles in per_step[link].items():
            queued = [p for p, v in vehicles if v < queue_mps]
            qveh.append(len(queued))
            if queued and length is not None:
                qlens.append(max(0.0, length - min(queued)))
            else:
                qlens.append(0.0)
        all_speeds = [s for b in L["bins"].values() for s in b]
        out[link] = {
            "veh": len(L["veh"]),
            "flow_vph": len(L["veh"]) * 3600.0 / (t1 - t0),
            "bins": {b: mean(v) for b, v in L["bins"].items()},
            "speed_kmh": mean(all_speeds),
            "tt_s": mean(tts[link]),
            "tt_n": len(tts[link]),
            "q_max_m": max(qlens, default=0.0),
            "q_mean_m": mean(qlens) if qlens else 0.0,
            "q_max_veh": max(qveh, default=0),
            "length_m": length if length is not None else float("nan"),
        }
    net = {
        "vehicles": len(tracks),
        "veh_hours": len(records) * dt / 3600.0,
        "veh_km": sum(r[4] for r in records) * dt / 1000.0,
        "trip_s": mean(trips),
        "trip_n": len(trips),
    }
    net["speed_kmh"] = net["veh_km"] / net["veh_hours"] if net["veh_hours"] else float("nan")
    return out, net


def link_order(name):
    return (1, 0, name) if name == CONNECTORS else (0, int(name) if name.isdigit() else 1 << 30, name)


def compare(ref, mod, geh_limit, speed_floor):
    rows = []
    speed_pairs_all = []
    for link in sorted(set(ref) | set(mod), key=link_order):
        r = ref.get(link)
        m = mod.get(link)
        rv = r["flow_vph"] if r else 0.0
        mv = m["flow_vph"] if m else 0.0
        pairs = []
        if r and m:
            pairs = [(m["bins"][b], r["bins"][b]) for b in sorted(set(r["bins"]) & set(m["bins"]))]
            speed_pairs_all.extend(pairs)
        nan = float("nan")
        rows.append(
            {
                "link": link,
                "vissim_len_m": r["length_m"] if r else nan,
                "sumo_len_m": m["length_m"] if m else nan,
                "vissim_veh": r["veh"] if r else 0,
                "sumo_veh": m["veh"] if m else 0,
                "vissim_vph": rv,
                "sumo_vph": mv,
                "geh": geh(mv, rv),
                "vissim_kmh": r["speed_kmh"] if r else nan,
                "sumo_kmh": m["speed_kmh"] if m else nan,
                "speed_rmse_kmh": rmse(pairs),
                "speed_mape_pct": mape(pairs, speed_floor),
                "speed_bins": len(pairs),
                "vissim_tt_s": r["tt_s"] if r else nan,
                "sumo_tt_s": m["tt_s"] if m else nan,
                "tt_err_pct": pct_err(m["tt_s"], r["tt_s"]) if r and m else nan,
                # travel time per metre: removes the VISSIM/SUMO link length mismatch
                "pace_err_pct": (
                    pct_err(m["tt_s"] / m["length_m"], r["tt_s"] / r["length_m"]) if r and m else nan
                ),
                "vissim_tt_n": r["tt_n"] if r else 0,
                "sumo_tt_n": m["tt_n"] if m else 0,
                "vissim_qmax_m": r["q_max_m"] if r else 0.0,
                "sumo_qmax_m": m["q_max_m"] if m else 0.0,
                "q_err_m": (m["q_max_m"] if m else 0.0) - (r["q_max_m"] if r else 0.0),
                "vissim_qmean_m": r["q_mean_m"] if r else 0.0,
                "sumo_qmean_m": m["q_mean_m"] if m else 0.0,
                "vissim_qmax_veh": r["q_max_veh"] if r else 0,
                "sumo_qmax_veh": m["q_max_veh"] if m else 0,
            }
        )
    real = [x for x in rows if x["link"] != CONNECTORS]
    flow_pairs = [(x["sumo_vph"], x["vissim_vph"]) for x in real]
    q_pairs = [(x["sumo_qmax_m"], x["vissim_qmax_m"]) for x in real]
    tt_pairs = [
        (x["sumo_tt_s"], x["vissim_tt_s"])
        for x in real
        if not math.isnan(x["sumo_tt_s"]) and not math.isnan(x["vissim_tt_s"])
    ]
    summary = {
        "links": len(real),
        "geh_lt_limit_pct": 100.0 * sum(x["geh"] < geh_limit for x in real) / len(real) if real else float("nan"),
        "geh_mean": mean([x["geh"] for x in real]),
        "geh_max": max((x["geh"] for x in real), default=float("nan")),
        "geh_total_flow": geh(sum(m for m, _ in flow_pairs), sum(r for _, r in flow_pairs)),
        "flow_rmse_vph": rmse(flow_pairs),
        "flow_mape_pct": mape(flow_pairs),
        "speed_rmse_kmh": rmse(speed_pairs_all),
        "speed_mape_pct": mape(speed_pairs_all, speed_floor),
        "qmax_rmse_m": rmse(q_pairs),
        "qmax_mape_pct": mape(q_pairs, 1.0),
        "link_tt_rmse_s": rmse(tt_pairs),
        "link_tt_mape_pct": mape(tt_pairs),
        "link_pace_mape_pct": mape(
            [
                (x["sumo_tt_s"] / x["sumo_len_m"], x["vissim_tt_s"] / x["vissim_len_m"])
                for x in real
                if not math.isnan(x["pace_err_pct"])
            ]
        ),
    }
    return rows, summary


# ---------------------------------------------------------------------------
# Output
# ---------------------------------------------------------------------------

def fmt(v, digits=1):
    if isinstance(v, float):
        return "-" if math.isnan(v) else f"{v:.{digits}f}"
    return str(v)


def print_table(rows):
    cols = [
        ("link", "link", 0, 10),
        ("vissim_veh", "V veh", 0, 6),
        ("sumo_veh", "S veh", 0, 6),
        ("geh", "GEH", 2, 6),
        ("vissim_kmh", "V km/h", 1, 7),
        ("sumo_kmh", "S km/h", 1, 7),
        ("speed_rmse_kmh", "RMSE", 1, 6),
        ("speed_mape_pct", "MAPE%", 1, 6),
        ("vissim_tt_s", "V tt s", 1, 7),
        ("sumo_tt_s", "S tt s", 1, 7),
        ("tt_err_pct", "tt err%", 1, 8),
        ("pace_err_pct", "pace%", 1, 7),
        ("vissim_qmax_m", "V q m", 1, 7),
        ("sumo_qmax_m", "S q m", 1, 7),
        ("vissim_qmax_veh", "V qv", 0, 5),
        ("sumo_qmax_veh", "S qv", 0, 5),
    ]
    print(" ".join(f"{h:>{w}}" for _, h, _, w in cols))
    print(" ".join("-" * w for _, _, _, w in cols))
    for row in rows:
        print(" ".join(f"{fmt(row[k], d):>{w}}" for k, _, d, w in cols))


def write_csv(path, rows):
    with open(path, "w", newline="", encoding="utf-8") as fh:
        w = csv.DictWriter(fh, fieldnames=list(rows[0].keys()))
        w.writeheader()
        for row in rows:
            w.writerow({k: (round(v, 4) if isinstance(v, float) else v) for k, v in row.items()})


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--vissim-csv", default=DEFAULT_VISSIM_CSV)
    ap.add_argument("--scenario-dir", default=DEFAULT_SCENARIO_DIR)
    ap.add_argument("--net", help=f"network file (default <scenario-dir>/{DEFAULT_NET})")
    ap.add_argument("--routes", help=f"route file to scale (default <scenario-dir>/{DEFAULT_ROUTES})")
    ap.add_argument("--sumo", default=DEFAULT_SUMO)
    ap.add_argument("--demand-scale", type=float, default=1.0, help="multiply every flow by this factor")
    ap.add_argument("--begin", type=float, default=0.0)
    ap.add_argument("--end", type=float, default=60.0)
    ap.add_argument("--step-length", type=float, default=0.1)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--bin", type=float, default=1.0, help="speed time-bin width in s (default 1)")
    ap.add_argument("--queue-speed", type=float, default=5.0, help="queued below this speed, km/h (VISSIM default 5)")
    ap.add_argument("--geh-limit", type=float, default=5.0)
    ap.add_argument("--work-dir", default=os.path.join(tempfile.gettempdir(), "dense_validation"))
    ap.add_argument("--sumo-fcd", help="use an existing SUMO FCD file instead of running sumo")
    ap.add_argument("--out", default="dense_validation.csv", help="per-link CSV; network CSV is <out>_network.csv")
    args = ap.parse_args()

    if args.demand_scale <= 0:
        ap.error("--demand-scale must be > 0")
    if args.end <= args.begin:
        ap.error("--end must be greater than --begin")
    args.net = args.net or os.path.join(args.scenario_dir, DEFAULT_NET)
    args.routes = args.routes or os.path.join(args.scenario_dir, DEFAULT_ROUTES)

    warnings = {"teleports": "", "collisions": "", "emergency_braking": ""}
    if args.sumo_fcd:
        fcd = args.sumo_fcd
    else:
        fcd, log = run_sumo(args, args.work_dir)
        warnings = count_warnings(log)

    vis_records, vis_dt, vis_lengths = load_vissim(args.vissim_csv)
    sumo_records, sumo_dt = load_sumo(fcd)
    sumo_lengths = load_net_lengths(args.net)
    queue_mps = args.queue_speed / MPS_TO_KMH

    ref_links, ref_net = analyse(vis_records, vis_dt, vis_lengths, args.begin, args.end, args.bin, queue_mps)
    mod_links, mod_net = analyse(sumo_records, sumo_dt, sumo_lengths, args.begin, args.end, args.bin, queue_mps)
    rows, summary = compare(ref_links, mod_links, args.geh_limit, args.queue_speed)

    print(f"demand scale {args.demand_scale:g}  window {args.begin:g}-{args.end:g} s  fcd {fcd}")
    if args.demand_scale != 1.0:
        print("note: the VISSIM reference is the base-demand run; errors include the demand increase")
    print_table(rows)

    network = [
        ("demand_scale", args.demand_scale),
        ("vissim_vehicles", ref_net["vehicles"]),
        ("sumo_vehicles", mod_net["vehicles"]),
        ("links_compared", summary["links"]),
        (f"links_geh_lt_{args.geh_limit:g}_pct", summary["geh_lt_limit_pct"]),
        ("geh_mean", summary["geh_mean"]),
        ("geh_max", summary["geh_max"]),
        ("geh_total_link_flow", summary["geh_total_flow"]),
        ("flow_rmse_vph", summary["flow_rmse_vph"]),
        ("flow_mape_pct", summary["flow_mape_pct"]),
        ("speed_rmse_kmh", summary["speed_rmse_kmh"]),
        ("speed_mape_pct", summary["speed_mape_pct"]),
        ("vissim_net_speed_kmh", ref_net["speed_kmh"]),
        ("sumo_net_speed_kmh", mod_net["speed_kmh"]),
        ("net_speed_err_pct", pct_err(mod_net["speed_kmh"], ref_net["speed_kmh"])),
        ("qmax_rmse_m", summary["qmax_rmse_m"]),
        ("qmax_mape_pct", summary["qmax_mape_pct"]),
        ("link_tt_rmse_s", summary["link_tt_rmse_s"]),
        ("link_tt_mape_pct", summary["link_tt_mape_pct"]),
        ("link_pace_mape_pct", summary["link_pace_mape_pct"]),
        ("vissim_veh_hours", ref_net["veh_hours"]),
        ("sumo_veh_hours", mod_net["veh_hours"]),
        ("veh_hours_err_pct", pct_err(mod_net["veh_hours"], ref_net["veh_hours"])),
        ("vissim_trip_s", ref_net["trip_s"]),
        ("sumo_trip_s", mod_net["trip_s"]),
        ("vissim_trips", ref_net["trip_n"]),
        ("sumo_trips", mod_net["trip_n"]),
        ("trip_time_err_pct", pct_err(mod_net["trip_s"], ref_net["trip_s"])),
        ("sumo_teleports", warnings["teleports"]),
        ("sumo_collisions", warnings["collisions"]),
        ("sumo_emergency_braking", warnings["emergency_braking"]),
    ]
    print()
    print("network")
    for k, v in network:
        print(f"  {k:<26} {fmt(v, 3)}")

    write_csv(args.out, rows)
    stem, ext = os.path.splitext(args.out)
    net_path = f"{stem}_network{ext or '.csv'}"
    with open(net_path, "w", newline="", encoding="utf-8") as fh:
        w = csv.writer(fh)
        w.writerow(("metric", "value"))
        for k, v in network:
            w.writerow((k, round(v, 4) if isinstance(v, float) else v))
    print(f"wrote {args.out} and {net_path}")


if __name__ == "__main__":
    main()
