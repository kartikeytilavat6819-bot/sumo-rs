#!/usr/bin/env python3
"""Parameter sweep for Project1: Rust SUMO engine vs the VISSIM oracle.

Each config (car-following mode x W74 params x vType attributes) is run for every seed with the
built `sumo` binary. Each run's FCD output is compared per link with the VISSIM reference CSV
(signals off, 0.1 s rows, speeds in mph). Configs are ranked collision-free first, then by
mean link MAE.

Metric (same as calibration 2/3): for each link and each 0.1 s step where both sims have a vehicle on
that link, error = |SUMO link-mean speed - VISSIM link-mean speed| (mph). We average this per link,
then over the links that overlap ("mae"). "pooled" weights each link by its overlap steps instead.
Collisions and emergency brakes are counted from the engine's warnings (`--collision.action warn`).

Example (about 2 min):
    python tools\\vissim\\sweep_engine.py --models secure,fullmodel ^
        --vt security=def,0 --vt accel=def,3.5 --seeds 1-5 --jobs 4

Prerequisites: build the network and routes as in README.md (steps 1-2). The route
distributions are taken from the base Project1.rou.xml.
"""
import argparse
import collections
import csv
import itertools
import json
import os
import re
import statistics
import subprocess
import sys
import time
import xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

MPS_TO_MPH = 2.2369362920544
OC = r"C:\Users\karti\AppData\Local\Temp\opencode"
DEFAULTS = dict(
    sumo=r"C:\Users\karti\sumo-rs-target\debug\sumo.exe",
    net=OC + r"\project1_sumo\Project1.net.xml",
    base_rou=OC + r"\project1_sumo\Project1.rou.xml",
    ref=OC + r"\vissim_ref_60_nosig.csv",
    workdir=OC + r"\sweep_engine",
)
COLLISION_RE = re.compile(r"Vehicle '([^']+)'; collision with vehicle '([^']+)', lane='([^']+)'.*?time=([\d.]+)")
EBRAKE_RE = re.compile(r"emergency braking on lane '([^']+)'")


# ---------------------------------------------------------------- reference

def load_reference(path):
    """(link, t) -> list of speeds (mph); first appearance per vehicle -> (t, link)."""
    ref = collections.defaultdict(list)
    first = {}
    with open(path, encoding="utf-8") as fh:
        for row in csv.DictReader(fh):
            t = round(float(row["t"]), 1)
            ref[(row["Link"], t)].append(float(row["Speed"]))
            first.setdefault(row["No"], (t, row["Link"]))
    return ref, first


# ---------------------------------------------------------------- scenario

def load_base_routes(path):
    text = open(path, encoding="utf-8").read()
    dists = "\n".join(re.findall(r"    <routeDistribution.*?</routeDistribution>", text, re.S))
    flows = re.findall(r'<flow id="flow_(\d+)".*?vehsPerHour="(\d+)"', text)
    if not dists or not flows:
        sys.exit("no routeDistribution/flow found in %s (run build_scenario.py first)" % path)
    return dists, flows


def demand_xml(kind, flows, first, end):
    if kind == "flow":  # the build_scenario.py demand
        return "\n".join(
            '    <flow id="flow_%s" type="vissimCar" route="rd_%s" vehsPerHour="%s" begin="0" end="%s" '
            'departLane="best" departSpeed="max"/>' % (link, link, vph, end) for link, vph in flows)
    # matched: VISSIM entry time and input link; the route is drawn from the same distribution
    known = {link for link, _ in flows}
    vehs = sorted(v for v in first.values() if v[1] in known)
    return "\n".join(
        '    <vehicle id="v%d_%s" type="vissimCar" route="rd_%s" depart="%.1f" departLane="best" departSpeed="max"/>'
        % (i, link, link, t) for i, (t, link) in enumerate(vehs))


def routes_xml(cfg, dists, demand):
    attrs = "".join(' %s="%s"' % kv for kv in cfg["vtype"])
    params = [("vissimW74", "true")]
    if cfg["model"] == "fullmodel":
        params.append(("vissimW74FullModel", "true"))
    params += [("w74ax", cfg["ax"]), ("w74bxAdd", cfg["bx_add"]), ("w74bxMult", cfg["bx_mult"])]
    plines = "\n".join('        <param key="%s" value="%s"/>' % kv for kv in params)
    return ('<?xml version="1.0" encoding="UTF-8"?>\n<routes>\n'
            '    <vType id="vissimCar" carFollowModel="Wiedemann"%s>\n%s\n    </vType>\n%s\n%s\n</routes>\n'
            % (attrs, plines, dists, demand))


# ---------------------------------------------------------------- scoring

def score_fcd(path, ref):
    sim = collections.defaultdict(list)
    ids = set()
    for ts in ET.parse(path).getroot().iter("timestep"):
        t = round(float(ts.get("time")), 1)
        for v in ts.iter("vehicle"):
            lane = v.get("lane")
            if lane.startswith(":"):  # internal junction lanes have no VISSIM link
                continue
            sim[(lane.rsplit("_", 1)[0], t)].append(float(v.get("speed")) * MPS_TO_MPH)
            ids.add(v.get("id"))

    def mean(x):
        return sum(x) / len(x)

    links = {}
    for link in sorted({k[0] for k in ref} | {k[0] for k in sim}, key=lambda s: (len(s), s)):
        steps = [t for (l, t) in ref if l == link and (link, t) in sim]
        err = [abs(mean(sim[(link, t)]) - mean(ref[(link, t)])) for t in steps]
        links[link] = dict(n=len(steps), mae=mean(err) if err else None)
    overlap = [l for l in links if links[l]["mae"] is not None]
    all_sim = [x for xs in sim.values() for x in xs]
    return dict(
        links=links,
        mae=mean([links[l]["mae"] for l in overlap]) if overlap else None,
        pooled=(sum(links[l]["mae"] * links[l]["n"] for l in overlap) / sum(links[l]["n"] for l in overlap))
        if overlap else None,
        net_mean=mean(all_sim) if all_sim else 0.0,
        n_veh=len(ids),
    )


def parse_warnings(stderr):
    lines = [w for w in stderr.splitlines() if w.strip() and "SUMO_HOME" not in w]
    col_lines = [m for m in map(COLLISION_RE.search, lines) if m]
    pairs = sorted({(m.group(1), m.group(2)) for m in col_lines})
    ebrakes = [m.group(1) for m in map(EBRAKE_RE.search, lines) if m]
    first_col = sorted({(m.group(1), m.group(2)): (m.group(3), float(m.group(4)))
                        for m in reversed(col_lines)}.items())
    return dict(
        collision_warnings=len(col_lines),  # one per step while overlapping (calibration-3 "collisions")
        collision_pairs=len(pairs),
        collisions=[dict(follower=f, leader=l, lane=lane, t=t) for (f, l), (lane, t) in first_col],
        ebrakes=len(ebrakes),
        ebrake_lanes=dict(collections.Counter(ebrakes)),
        other_warnings=[w for w in lines if not COLLISION_RE.search(w) and not EBRAKE_RE.search(w)][:5],
    )


# ---------------------------------------------------------------- running

def run_one(args, cfg, seed, dists, flows, first, ref):
    # SUMO splits file options on ',' so the directory uses the config index, not the key
    rundir = os.path.join(args.workdir, "%s_c%03d_s%d" % (args.tag, cfg["idx"], seed))
    os.makedirs(rundir, exist_ok=True)
    rou = os.path.join(rundir, "run.rou.xml")
    fcd = os.path.join(rundir, "fcd.xml")
    with open(rou, "w", encoding="utf-8") as fh:
        fh.write(routes_xml(cfg, dists, demand_xml(cfg["demand"], flows, first, args.end)))
    cmd = [args.sumo, "-n", args.net, "-r", rou, "-b", "0", "-e", str(args.end),
           "--step-length", str(args.step), "--seed", str(seed), "--fcd-output", fcd,
           "--no-step-log", "--collision.action", "warn"]
    for attempt in (1, 2):
        if os.path.exists(fcd):
            os.remove(fcd)
        proc = subprocess.run(cmd, capture_output=True, text=True)
        if proc.returncode != 0:
            return dict(key=cfg["key"], seed=seed, error="rc=%s %s" % (proc.returncode, proc.stderr[-400:]))
        try:
            sc = score_fcd(fcd, ref)
            break
        except (ET.ParseError, FileNotFoundError):  # empty FCD was seen once in calibration 3: retry once
            if attempt == 2:
                return dict(key=cfg["key"], seed=seed, error="rc=%s %s" % (proc.returncode, proc.stderr[-400:]))
    sc.update(parse_warnings(proc.stderr))
    sc.update(key=cfg["key"], seed=seed, rc=proc.returncode)
    if not args.keep:
        os.remove(fcd)
    return sc


def aggregate(configs, runs):
    by_key = collections.defaultdict(list)
    for r in runs:
        by_key[r["key"]].append(r)
    rows = []
    for cfg in configs:
        rs = [r for r in by_key[cfg["key"]] if "error" not in r and r["mae"] is not None]
        errs = len(by_key[cfg["key"]]) - len(rs)
        if not rs:
            rows.append(dict(cfg, runs=0, errors=errs, mae=None))
            continue
        maes = [r["mae"] for r in rs]
        lane_counts = collections.Counter()
        for r in rs:
            lane_counts.update(c["lane"] for c in r["collisions"])
        rows.append(dict(
            cfg, runs=len(rs), errors=errs,
            mae=statistics.mean(maes), mae_sd=statistics.pstdev(maes),
            pooled=statistics.mean(r["pooled"] for r in rs),
            net_mean=statistics.mean(r["net_mean"] for r in rs),
            collision_warnings=sum(r["collision_warnings"] for r in rs),
            collision_pairs=sum(r["collision_pairs"] for r in rs),
            collision_runs=sum(r["collision_pairs"] > 0 for r in rs),
            collision_lanes=dict(lane_counts),
            ebrakes=sum(r["ebrakes"] for r in rs),
            ebrake_runs=sum(r["ebrakes"] > 0 for r in rs),
        ))
    # rank: collision-free first, then fewer emergency brakes is only a tie-break after MAE
    rows.sort(key=lambda r: (r["mae"] is None, r.get("collision_runs", 0) > 0, r["mae"] or 0, r.get("ebrakes", 0)))
    return rows


# ---------------------------------------------------------------- CLI

def csv_list(s):
    return [x.strip() for x in s.split(",") if x.strip()]


def seed_list(s):
    out = []
    for part in csv_list(s):
        a, _, b = part.partition("-")
        out += list(range(int(a), int(b) + 1)) if b else [int(a)]
    return out


def build_configs(args):
    vt_axes = []
    for spec in args.vt:
        k, _, vals = spec.partition("=")
        if not vals:
            sys.exit("--vt expects KEY=V1,V2,... (use 'def' to leave the attribute unset): %r" % spec)
        vt_axes.append([(k, v) for v in csv_list(vals)])
    configs = []
    for model, demand, ax, bxa, bxm, *vt in itertools.product(
            args.models, args.demand, args.ax, args.bx_add, args.bx_mult, *vt_axes):
        vtype = tuple((k, v) for k, v in vt if v != "def")
        vt_tag = ",".join("%s=%s" % kv for kv in vtype) or "def"
        key = "%s_%s_ax%s_ba%s_bm%s_%s" % (model, demand, ax, bxa, bxm, vt_tag)
        configs.append(dict(idx=len(configs), key=key, model=model, demand=demand,
                            ax=ax, bx_add=bxa, bx_mult=bxm, vtype=vtype, vt_tag=vt_tag))
    return configs


def fmt(x, spec=".2f"):
    return "-" if x is None else format(x, spec)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0],
                                 formatter_class=argparse.RawDescriptionHelpFormatter, epilog=__doc__)
    ap.add_argument("--sumo", default=DEFAULTS["sumo"], help="built Rust sumo binary")
    ap.add_argument("--net", default=DEFAULTS["net"])
    ap.add_argument("--base-rou", default=DEFAULTS["base_rou"], help="routes from build_scenario.py")
    ap.add_argument("--ref", default=DEFAULTS["ref"], help="VISSIM reference CSV")
    ap.add_argument("--workdir", default=DEFAULTS["workdir"], help="per-run files and results")
    ap.add_argument("--models", type=csv_list, default=["secure", "fullmodel"],
                    help="secure (vissimW74 secure gap) and/or fullmodel (vissimW74FullModel)")
    ap.add_argument("--demand", type=csv_list, default=["flow"], help="flow and/or matched")
    ap.add_argument("--ax", type=csv_list, default=["2.0"], help="w74ax values")
    ap.add_argument("--bx-add", type=csv_list, default=["2.0"], help="w74bxAdd values")
    ap.add_argument("--bx-mult", type=csv_list, default=["3.0"], help="w74bxMult values")
    ap.add_argument("--vt", action="append", default=[], metavar="KEY=V1,V2",
                    help="vType attribute axis, repeatable; 'def' = unset (e.g. --vt security=def,0,1)")
    ap.add_argument("--seeds", type=seed_list, default=seed_list("1-5"), help="e.g. 1-10 or 1,4,7")
    ap.add_argument("--end", type=int, default=60)
    ap.add_argument("--step", default="0.1")
    ap.add_argument("--jobs", type=int, default=4, help="parallel sumo processes (16 GB machine: keep it small)")
    ap.add_argument("--top", type=int, default=10)
    ap.add_argument("--tag", default="sweep", help="output file prefix inside --workdir")
    ap.add_argument("--keep", action="store_true", help="keep per-run fcd.xml")
    args = ap.parse_args()

    for p in (args.sumo, args.net, args.base_rou, args.ref):
        if not os.path.exists(p):
            sys.exit("missing: %s" % p)
    bad = set(args.models) - {"secure", "fullmodel"} or set(args.demand) - {"flow", "matched"}
    if bad:
        sys.exit("unknown model/demand: %s" % ", ".join(sorted(bad)))
    os.makedirs(args.workdir, exist_ok=True)

    ref, first = load_reference(args.ref)
    dists, flows = load_base_routes(args.base_rou)
    configs = build_configs(args)
    jobs = [(c, s) for c in configs for s in args.seeds]
    print("%d configs x %d seeds = %d runs, %d parallel, binary %s"
          % (len(configs), len(args.seeds), len(jobs), args.jobs, args.sumo), flush=True)

    t0 = time.time()
    runs = []
    with ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
        futs = [pool.submit(run_one, args, c, s, dists, flows, first, ref) for c, s in jobs]
        for i, f in enumerate(futs, 1):
            r = f.result()
            runs.append(r)
            msg = r.get("error") or "mae %s col %d eb %d" % (fmt(r["mae"]), r["collision_pairs"], r["ebrakes"])
            print("[%d/%d %4.0fs] %s s%d: %s" % (i, len(jobs), time.time() - t0, r["key"], r["seed"], msg), flush=True)

    rows = aggregate(configs, runs)
    json_path = os.path.join(args.workdir, args.tag + "_runs.json")
    csv_path = os.path.join(args.workdir, args.tag + "_summary.csv")
    with open(json_path, "w", encoding="utf-8") as fh:
        json.dump(dict(argv=sys.argv[1:], binary=args.sumo, runs=runs), fh, indent=1)
    cols = ["model", "demand", "ax", "bx_add", "bx_mult", "vt_tag", "runs", "errors", "mae", "mae_sd", "pooled",
            "net_mean", "collision_pairs", "collision_runs", "collision_warnings", "ebrakes", "ebrake_runs",
            "collision_lanes"]
    with open(csv_path, "w", newline="", encoding="utf-8") as fh:
        w = csv.writer(fh)
        w.writerow(cols)
        for r in rows:
            w.writerow([json.dumps(r.get(c)) if c == "collision_lanes" else
                        (round(r[c], 4) if isinstance(r.get(c), float) else r.get(c, "")) for c in cols])

    vis_mean = statistics.mean(x for xs in ref.values() for x in xs)
    print("\nVISSIM network mean %.2f mph.  Ranked: collision-free first, then mean link MAE (mph)." % vis_mean)
    hdr = "%-4s %-9s %-6s %-14s %-28s %12s %7s %6s %10s %9s"
    print(hdr % ("#", "model", "demand", "ax/bxA/bxM", "vType", "MAE +- sd", "pooled", "net", "col(runs)", "eb(runs)"))
    for i, r in enumerate(rows[:args.top], 1):
        if r["mae"] is None:
            print("%-4d %s: no successful runs (%d errors, see *_runs.json)" % (i, r["key"], r["errors"]))
            continue
        print(hdr % (i, r["model"], r["demand"], "%s/%s/%s" % (r["ax"], r["bx_add"], r["bx_mult"]), r["vt_tag"],
                     "%.2f +- %.2f" % (r["mae"], r["mae_sd"]), fmt(r["pooled"]), fmt(r["net_mean"]),
                     "%d(%d/%d)" % (r["collision_pairs"], r["collision_runs"], r["runs"]),
                     "%d(%d/%d)" % (r["ebrakes"], r["ebrake_runs"], r["runs"])))
    colliding = [r for r in rows if r.get("collision_runs")]
    if colliding:
        print("\n%d/%d configs collide. Collisions by lane (first contact per pair): %s" % (
            len(colliding), len(rows),
            dict(sum((collections.Counter(r["collision_lanes"]) for r in colliding), collections.Counter()))))
    w74_keys = collections.defaultdict(set)
    for r in rows:
        if r["mae"] is not None:
            w74_keys[(r["model"], r["demand"], r["vt_tag"])].add(round(r["mae"], 9))
    if len({(c["ax"], c["bx_add"], c["bx_mult"]) for c in configs}) > 1:
        spread = max(max(v) - min(v) for v in w74_keys.values())
        print("W74 params (ax/bxAdd/bxMult): max MAE spread across their values = %.4f mph%s"
              % (spread, " (inert)" if spread == 0 else ""))
    print("wrote %s\n      %s" % (csv_path, json_path))


if __name__ == "__main__":
    main()
