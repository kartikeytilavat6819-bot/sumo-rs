#!/usr/bin/env python3
"""Re-run the 81 FullModel vType variants (calibration 3 grid) on the true-scale Project1 net.

Grid: security{def,0,1} x estimation{def,0,1} x accel{def,1.5,3.5} x speedFactor{def,0.9,1.0} (as sweep_engine.py),
vissimW74FullModel=true, seeds 1-3, 60 s, step 0.1. The rebuilt Project1.rou.xml (vType distribution, exp flows, buses)
is the template: each variant overrides the attributes on the car vTypes (vissim_*) and adds the FullModel param to all
vTypes, so the old sweep_engine route builder (single vissimCar type) is not used. Collisions are counted from
`--collision-output` (distinct collider/victim pairs per run); emergency brakes from the engine's warnings on stderr
(this engine has no `--emergency-brake` output option). Writes %TEMP%\\opencode\\vtype_collision_rerun.csv.

    python tools\\vissim\\vtype_collision_rerun.py [--jobs 4] [--seeds 1-3]
    python tools\\vissim\\vtype_collision_rerun.py --self-test
"""
import argparse
import csv
import itertools
import os
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import sweep_engine as se  # noqa: E402

AXES = [("security", ["def", "0", "1"]), ("estimation", ["def", "0", "1"]),
        ("accel", ["def", "1.5", "3.5"]), ("speedFactor", ["def", "0.9", "1.0"])]
OUT = os.path.join(os.environ.get("TEMP", tempfile.gettempdir()), "opencode")


def parse_collision_xml(path):
    """-> list of dict(time, lane, collider, victim) in file order; [] if the file is missing/empty."""
    try:
        root = ET.parse(path).getroot()
    except (ET.ParseError, FileNotFoundError):
        return []
    return [dict(time=float(c.get("time")), lane=c.get("lane"), collider=c.get("collider"), victim=c.get("victim"))
            for c in root.iter("collision")]


def distinct(cols):
    """One entry per (collider, victim) pair, first contact."""
    seen = {}
    for c in cols:
        seen.setdefault((c["collider"], c["victim"]), c)
    return list(seen.values())


def variants():
    out = []
    for i, vals in enumerate(itertools.product(*[v for _, v in AXES])):
        vt = tuple((k, v) for (k, _), v in zip(AXES, vals) if v != "def")
        tag = ",".join("%s=%s" % kv for kv in vt) or "def"
        out.append(dict(idx=i, key=tag, model="fullmodel", ax="2.0", bx_add="2.0", bx_mult="3.0", vtype=vt, tag=tag))
    return out


def variant_routes(template, vtype, out):
    """Write the template routes with the variant's vType attributes (car vTypes only) + FullModel param (all)."""
    tree = ET.parse(template)
    for vt in tree.getroot().iter("vType"):
        if vt.get("id").startswith("vissim_"):
            for k, v in vtype:
                vt.set(k, v)
        ET.SubElement(vt, "param", key="vissimW74FullModel", value="true")
    ET.indent(tree)
    tree.write(out, encoding="utf-8", xml_declaration=True)


def run_one(args, cfg, seed):
    rundir = os.path.join(args.workdir, "v%02d_s%d" % (cfg["idx"], seed))
    os.makedirs(rundir, exist_ok=True)
    rou, colf = os.path.join(rundir, "run.rou.xml"), os.path.join(rundir, "collisions.xml")
    variant_routes(args.base_rou, cfg["vtype"], rou)
    if os.path.exists(colf):
        os.remove(colf)
    proc = subprocess.run([args.sumo, "-n", args.net, "-r", rou, "-b", "0", "-e", str(args.end),
                           "--step-length", args.step, "--seed", str(seed), "--no-step-log",
                           "--collision.action", "warn", "--collision-output", colf],
                          capture_output=True, text=True)
    if proc.returncode != 0:
        return dict(variant=cfg["tag"], seed=seed, error="rc=%s %s" % (proc.returncode, proc.stderr[-300:]))
    cols = parse_collision_xml(colf)
    w = se.parse_warnings(proc.stderr)
    return dict(variant=cfg["tag"], seed=seed, collisions=len(distinct(cols)), records=len(cols),
                warn_pairs=w["collision_pairs"], ebrakes=w["ebrakes"], first=min(cols, key=lambda c: c["time"]) if cols else None)


def summarize(runs):
    """-> (N collisions, R runs, {variant: collisions}, sorted [(variant, n)] desc)"""
    ok = [r for r in runs if "error" not in r]
    per = {}
    for r in ok:
        per[r["variant"]] = per.get(r["variant"], 0) + r["collisions"]
    top = sorted(((v, n) for v, n in per.items() if n), key=lambda x: (-x[1], x[0]))
    return sum(per.values()), len(ok), per, top


def self_test():
    p = os.path.join(tempfile.mkdtemp(), "c.xml")
    with open(p, "w") as fh:
        fh.write('<collisions>'
                 '<collision time="12.30" type="vehicle" lane="19_0" pos="5" collider="f.3" victim="f.1"/>'
                 '<collision time="12.40" type="vehicle" lane="19_0" pos="6" collider="f.3" victim="f.1"/>'
                 '<collision time="9.00" type="vehicle" lane="6_0" pos="2" collider="f.9" victim="f.8"/></collisions>')
    cols = parse_collision_xml(p)
    assert len(cols) == 3 and len(distinct(cols)) == 2
    runs = [dict(variant="a", seed=1, collisions=2), dict(variant="a", seed=2, collisions=0),
            dict(variant="b", seed=1, collisions=0), dict(variant="c", seed=1, error="x")]
    n, r, per, top = summarize(runs)
    assert (n, r, top) == (2, 3, [("a", 2)]), (n, r, top)
    assert parse_collision_xml(p + ".missing") == []
    t = os.path.join(os.path.dirname(p), "t.rou.xml")
    open(t, "w").write('<routes><vType id="vissim_1" accel="2"/><vType id="vissimBus_1"/></routes>')
    variant_routes(t, (("accel", "3.5"),), t + ".o")
    v = {e.get("id"): e for e in ET.parse(t + ".o").getroot()}
    assert v["vissim_1"].get("accel") == "3.5" and v["vissimBus_1"].get("accel") is None
    assert all(e.find("param").get("key") == "vissimW74FullModel" for e in v.values())
    assert len(variants()) == 81 and variants()[0]["tag"] == "def"
    print("self-test ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--sumo", default=se.DEFAULTS["sumo"])
    ap.add_argument("--net", default=se.DEFAULTS["net"])
    ap.add_argument("--base-rou", default=se.DEFAULTS["base_rou"])
    ap.add_argument("--workdir", default=os.path.join(OUT, "vtype_collision_rerun"))
    ap.add_argument("--seeds", type=se.seed_list, default=se.seed_list("1-3"))
    ap.add_argument("--end", type=int, default=60)
    ap.add_argument("--step", default="0.1")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--csv", default=os.path.join(OUT, "vtype_collision_rerun.csv"))
    args = ap.parse_args()
    if args.self_test:
        return self_test()
    for p in (args.sumo, args.net, args.base_rou):
        if not os.path.exists(p):
            sys.exit("missing: %s" % p)
    os.makedirs(args.workdir, exist_ok=True)
    cfgs = variants()
    jobs = [(c, s) for c in cfgs for s in args.seeds]
    print("%d variants x %d seeds = %d runs, net %s" % (len(cfgs), len(args.seeds), len(jobs), args.net), flush=True)
    with ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
        runs = list(pool.map(lambda j: run_one(args, j[0], j[1]), jobs))

    os.makedirs(os.path.dirname(args.csv), exist_ok=True)
    with open(args.csv, "w", newline="", encoding="utf-8") as fh:
        w = csv.writer(fh)
        w.writerow(["variant", "seed", "collisions", "collision_records", "warn_pairs", "ebrakes", "error"])
        for r in runs:
            w.writerow([r["variant"], r["seed"], r.get("collisions", ""), r.get("records", ""),
                        r.get("warn_pairs", ""), r.get("ebrakes", ""), r.get("error", "")])
    errs = [r for r in runs if "error" in r]
    n, nr, per, top = summarize(runs)
    eb = {}
    for r in runs:
        eb[r["variant"]] = eb.get(r["variant"], 0) + r.get("ebrakes", 0)
    print("emergency brakes: %d total, variants with any: %d/81; sumo errors: %d runs"
          % (sum(eb.values()), sum(1 for v in eb.values() if v), len(errs)))
    for r in errs[:3]:
        print("  error %s s%d: %s" % (r["variant"], r["seed"], r["error"]))
    print("collisions: %d in %d runs, variants affected: %d/81" % (n, nr, len(top)))
    if n:
        print("top variants:")
        for v, c in top[:5]:
            print("  %-45s %d" % (v, c))
        f = min((r for r in runs if r.get("first")), key=lambda r: r["first"]["time"])["first"]
        fr = next(r for r in runs if r.get("first") is f)
        print("first collision: t=%.2f edge/lane=%s follower(collider)=%s leader(victim)=%s [variant %s, seed %d]"
              % (f["time"], f["lane"], f["collider"], f["victim"], fr["variant"], fr["seed"]))
    print("wrote %s" % args.csv)


if __name__ == "__main__":
    main()
