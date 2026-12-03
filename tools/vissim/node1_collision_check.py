#!/usr/bin/env python3
"""Re-measure collisions and minimum same-lane bumper gap on the Project1 scenario, per seed.

Needs the scenario from build_scenario.py (see README.md). Exit 1 if any seed has a collision or a gap < 13 ft
(VISSIM never has a closer same-lane pair).
"""
import argparse
import os
import re
import subprocess
import sys
import xml.etree.ElementTree as ET

SUMO = r"C:\Users\karti\sumo-rs-target\debug\sumo.exe"
OUTDIR = r"C:\Users\karti\AppData\Local\Temp\opencode\project1_sumo"
MIN_GAP_FT = 13.0
FT = 0.3048
DEFAULT_LENGTH = 5.0

# "Vehicle 'a' collision with vehicle 'b', lane='e_0', gap=-0.50, time=12.00, stage=move."
COLLISION_RE = re.compile(r"[Cc]ollision with vehicle '([^']*)', lane='([^']*)'.*?time=([-\d.]+)")
COLLISION_RE_FIRST = re.compile(r"Vehicle '([^']*)' collision")


def parse_collisions(text):
    """-> list of (lane, time, ego, foe)"""
    out = []
    for line in text.splitlines():
        m = COLLISION_RE.search(line)
        if m:
            e = COLLISION_RE_FIRST.search(line)
            out.append((m.group(2), float(m.group(3)), e.group(1) if e else "?", m.group(1)))
    return out


def lane_gaps(rows):
    """rows: [(lane, pos, length)] of one time step -> min bumper gap [m] over same-lane neighbours, or None."""
    by_lane = {}
    for lane, pos, length in rows:
        by_lane.setdefault(lane, []).append((pos, length))
    best = None
    for vs in by_lane.values():
        vs.sort()
        for i in range(len(vs) - 1):
            gap = vs[i + 1][0] - vs[i + 1][1] - vs[i][0]  # leader rear bumper - follower front bumper
            if best is None or gap < best:
                best = gap
    return best


def vtype_lengths(rou_path):
    lengths = {}
    for _, el in ET.iterparse(rou_path):
        if el.tag == "vType":
            lengths[el.get("id")] = float(el.get("length", DEFAULT_LENGTH))
    return lengths


def min_fcd_gap(fcd_path, lengths):
    """-> (min gap [m], lane) over the whole FCD file; internal lanes (':...') are skipped."""
    best, best_lane = None, None
    rows = []
    for ev, el in ET.iterparse(fcd_path, events=("end",)):
        if el.tag == "vehicle":
            lane = el.get("lane")
            if lane and not lane.startswith(":"):
                rows.append((lane, float(el.get("pos")), lengths.get(el.get("type"), DEFAULT_LENGTH)))
        elif el.tag == "timestep":
            g = lane_gaps(rows)
            if g is not None and (best is None or g < best):
                best = g
                # lane of the tightest pair
                best_lane = tightest_lane(rows)
            rows = []
            el.clear()
    return best, best_lane


def tightest_lane(rows):
    by_lane = {}
    for lane, pos, length in rows:
        by_lane.setdefault(lane, []).append((pos, length))
    best, bl = None, None
    for lane, vs in by_lane.items():
        vs.sort()
        for i in range(len(vs) - 1):
            g = vs[i + 1][0] - vs[i + 1][1] - vs[i][0]
            if best is None or g < best:
                best, bl = g, lane
    return bl


def self_test():
    line = ("Warning: Vehicle 'f.3' collision with vehicle 'f.1', lane='12_1', gap=-0.50, time=42.30, "
            "stage=move.")
    assert parse_collisions(line) == [("12_1", 42.30, "f.3", "f.1")], parse_collisions(line)
    assert parse_collisions("Warning: something else") == []
    # follower at 10 m, leader at 30 m of length 5 m: rear bumper 25 -> gap 15 m = 49.2 ft; other lane ignored
    g = lane_gaps([("a_0", 10.0, 5.0), ("a_0", 30.0, 5.0), ("b_0", 11.0, 5.0)])
    assert abs(g - 15.0) < 1e-9 and abs(g / FT - 49.2126) < 1e-3, g
    assert lane_gaps([("a_0", 1.0, 5.0)]) is None
    print("self-test ok")


def run_seed(seed, sumo, outdir):
    fcd = os.path.join(outdir, "node1_check_%d.fcd.xml" % seed)
    r = subprocess.run([sumo, "-c", os.path.join(outdir, "Project1.sumocfg"), "--seed", str(seed), "--no-step-log",
                        "--fcd-output", fcd], capture_output=True, text=True)
    if r.returncode != 0 or not os.path.exists(fcd):
        sys.exit("sumo failed for seed %d:\n%s" % (seed, (r.stdout + r.stderr)[-2000:]))
    cols = parse_collisions(r.stdout + "\n" + r.stderr)
    gap, lane = min_fcd_gap(fcd, vtype_lengths(os.path.join(outdir, "Project1.rou.xml")))
    os.remove(fcd)
    return cols, gap, lane


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--seeds", type=int, default=10)
    p.add_argument("--sumo", default=SUMO)
    p.add_argument("--outdir", default=OUTDIR, help="build_scenario.py output folder")
    p.add_argument("--self-test", action="store_true")
    a = p.parse_args()
    if a.self_test:
        return self_test()
    total, bad = 0, False
    print("%4s %5s %10s %-12s %s" % ("seed", "coll", "min gap ft", "gap lane", "collisions (lane @ time)"))
    for seed in range(1, a.seeds + 1):
        cols, gap, lane = run_seed(seed, a.sumo, a.outdir)
        ft = None if gap is None else gap / FT
        total += len(cols)
        bad |= bool(cols) or (ft is not None and ft < MIN_GAP_FT)
        print("%4d %5d %10s %-12s %s" % (seed, len(cols), "-" if ft is None else "%.1f" % ft, lane or "-",
                                         "; ".join("%s @ %.1f" % (c[0], c[1]) for c in cols) or "-"))
    print("total collisions: %d" % total)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
