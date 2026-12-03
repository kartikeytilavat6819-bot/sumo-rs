#!/usr/bin/env python3
"""Multi-lane lane-change oracle: VISSIM vs SUMO (vissimW74LaneChange off/on x w74ax 1/4).

Project1 is single-lane, so lanechange_count_vs_vissim.md found every count 0. This script widens the busiest
through link(s) of a COPY of Project1.inpx to 2 lanes, runs VISSIM via COM (seeds N, 30 s warmup + 300 s, 0.1 s
trajectories, same CSV as vissim_ref\\*_traj.csv), replays VISSIM's own departures in SUMO on the same widened net
(replay_nosig_per_vehicle.md harness) and counts lane changes per link and direction on both sides.

  python tools/vissim/multilane_lc_oracle.py --seeds 1 2 3
  python tools/vissim/multilane_lc_oracle.py --self-test

Counting: a vehicle's lane index changes between two consecutive samples on the same link (VISSIM lane "<link>-<n>",
SUMO lane "<edge>_<n>"). Index up = left ("L"), down = right ("R"). Connectors / internal lanes and VISSIM type 300
(buses) are excluded on both sides; only samples with t >= 30.1 s count. Exit codes: 0 ok, 1 VISSIM total is 0 for a
seed (or self-test failed), 3 VISSIM COM / inputs unavailable (self-test still runs first).

Needs the scratch files used by lc_count_vs_vissim.py: %TEMP%\\opencode\\{replay_nosig\\run.py, p1demand\\frozen,
vissim_ref_scripts\\run_ref.py} and a real netconvert (pip eclipse-sumo) on PATH. The original .inpx is never written.
"""
import argparse
import collections
import copy
import csv
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
OC = os.path.join(os.environ.get("TEMP", tempfile.gettempdir()), "opencode")
OUT = os.path.join(OC, "multilane_lc")
INPX = r"D:\PROJECT1VISSIM\Project1.inpx"
RUN_REF = os.path.join(OC, "vissim_ref_scripts", "run_ref.py")
SUMO_SRC = r"C:\Users\karti\sumo-rs-target\debug\sumo.exe"
T_FIRST = 30.1  # first recorded sample (warmup 30 s, 0.1 s steps)
# options netconvert records when it loads a .net.xml (build_scenario.NET_OPTS)
NET_OPTS = ["--offset.disable-normalization", "true", "--no-turnarounds", "true", "--geometry.avoid-overlap", "false",
            "--geometry.min-radius.fix.railways", "false", "--geometry.max-grade.fix", "false"]


def log(*a):
    print(*a, file=sys.stderr, flush=True)


# ---------------------------------------------------------------- counting
def count_lane_changes(rows):
    """rows: iterable of (t, veh, link, lane_index) in time order -> Counter {(link, 'L'|'R'): n}.
    A change is counted when a vehicle keeps its link between two consecutive samples and the index differs."""
    last, c = {}, collections.Counter()
    for t, veh, link, lane in rows:
        if veh in last and last[veh][0] == link and last[veh][1] != lane and t >= T_FIRST - 1e-6:
            c[(link, "L" if lane > last[veh][1] else "R")] += 1
        last[veh] = (link, lane)
    return c


def vissim_rows(path):
    """(t, veh, link, lane_index) from a VISSIM trajectory CSV; connectors (link >= 10000) and type 300 skipped."""
    with open(path, encoding="utf-8") as fh:
        for r in csv.DictReader(fh):
            if r["veh_type"] == "300" or int(r["link"]) >= 10000:
                continue
            yield float(r["t"]), r["veh_no"], r["link"], int(r["lane"].rsplit("-", 1)[1])


def fcd_rows(path):
    for ev, el in ET.iterparse(path, events=("end",)):
        if el.tag != "timestep":
            continue
        t = float(el.get("time"))
        for v in el.iter("vehicle"):
            vid, lane = v.get("id"), v.get("lane")
            if vid.startswith("pt_") or lane.startswith(":"):
                continue
            e, i = lane.rsplit("_", 1)
            yield t, vid, e, int(i)
        el.clear()


# ---------------------------------------------------------------- inpx widening (VISSIM side)
def busiest_links(traj_csvs, inpx, n):
    """Mainline links with both an incoming and an outgoing connector, ranked by vehicle-samples in the given trajectories."""
    root = ET.parse(inpx).getroot()
    ins, outs = set(), set()
    for l in root.find("links"):
        a, b = l.find("fromLinkEndPt"), l.find("toLinkEndPt")
        if a is not None and b is not None:
            outs.add(a.get("link"))
            ins.add(b.get("link"))
    cnt = collections.Counter()
    for p in traj_csvs:
        with open(p, encoding="utf-8") as fh:
            for r in csv.DictReader(fh):
                if int(r["link"]) < 10000 and r["veh_type"] != "300":
                    cnt[r["link"]] += 1
    ranked = [l for l, _ in cnt.most_common() if l in ins and l in outs]
    return ranked[:n]


def widen_inpx(src, dst, links):
    """Write a copy of src to dst with each link in `links` widened to 2 lanes. Connectors are left on lane 1 only:
    VISSIM 2025 refuses to load the net ("network file could not be loaded") when a connector gets a second lane
    (tried: 2nd lane into / out of the widened link), so lane 2 is reachable by lane changing only, as in SUMO."""
    tree = ET.parse(src)
    for l in tree.getroot().find("links"):
        if l.find("fromLinkEndPt") is None and l.get("no") in links:
            lanes = l.find("lanes")
            lanes.append(copy.deepcopy(lanes[0]))
    tree.write(dst, encoding="utf-8", xml_declaration=True)


def stage_project(proj_dir, links, work):
    dst = os.path.join(work, "project")
    shutil.copytree(proj_dir, dst, ignore=shutil.ignore_patterns("*.err", "*.results", "__pycache__"))
    path = os.path.join(dst, os.path.basename(INPX))
    widen_inpx(path, path, links)
    return path


# ---------------------------------------------------------------- SUMO net widening
def widen_net(netconvert, net_in, net_out, links, work):
    """Plain round trip of net_in with edges `links` at 2 lanes; connections stay on lane 0 (as the VISSIM connectors)."""
    prefix = os.path.join(work, "plain")
    subprocess.run([netconvert, "-s", net_in, "-o", os.path.join(work, "rt.net.xml"), "--plain-output-prefix", prefix,
                    "--offset.disable-normalization", "true"], check=True, capture_output=True)
    edg = ET.parse(prefix + ".edg.xml")
    for e in edg.getroot().iter("edge"):
        if e.get("id") in links:
            e.set("numLanes", "2")
            ls = e.findall("lane")
            if ls:
                l1 = copy.deepcopy(ls[0])
                l1.set("index", "1")
                e.append(l1)
    edg.write(prefix + ".edg.xml", encoding="utf-8", xml_declaration=True)
    subprocess.run([netconvert, "-n", prefix + ".nod.xml", "-e", prefix + ".edg.xml", "-x", prefix + ".con.xml",
                    "-o", net_out] + NET_OPTS, check=True, capture_output=True)
    lanes = {e.get("id"): len(e.findall("lane")) for e in ET.parse(net_out).getroot().iter("edge")}
    assert all(lanes.get(l) == 2 for l in links), f"widened net lacks 2 lanes on {links}: {lanes}"


# ---------------------------------------------------------------- VISSIM
def vissim_available():
    try:
        import pythoncom  # noqa: F401
        import pywintypes
    except ImportError as exc:
        return f"pywin32 missing ({exc})"
    sys.path.insert(0, HERE)
    import run_vissim_headless as rvh
    if not any(c for _, c in rvh.probe_progids(pywintypes, rvh.PROGIDS)):
        return "no VISSIM COM ProgID registered"
    if not os.path.isfile(INPX):
        return f"{INPX} not found"
    if not os.path.isfile(RUN_REF):
        return f"{RUN_REF} not found"
    return None


def run_vissim(inpx, seed, traj):
    p = subprocess.run([sys.executable, RUN_REF, REPO, traj, "--", "--inpx", inpx, "--out", traj + ".links.csv",
                        "--seed", str(seed), "--duration", "300", "--warmup", "30", "--simres", "10",
                        "--disable-signal-controllers"], capture_output=True, text=True)
    if p.returncode != 0 or not os.path.isfile(traj):
        raise RuntimeError(f"VISSIM seed {seed} failed (rc {p.returncode}):\n{p.stderr[-1500:]}")


# ---------------------------------------------------------------- SUMO replay
def read_vissim(path):
    """per-vehicle departure record as replay_nosig/run.py read_vissim, from an arbitrary CSV."""
    veh = {}
    with open(path, encoding="utf-8") as fh:
        for r in csv.DictReader(fh):
            l = r["link"]
            link = "int" if int(l) >= 10000 else l
            v = veh.setdefault(r["veh_no"], dict(entry=round(float(r["entry_time"]), 1), elink=r["entry_link"],
                               elane=int(r["entry_lane"].split("-")[1]) - 1, type=r["veh_type"],
                               v0=float(r["speed"]), des=float(r["des_speed"]), path=[]))
            if link != "int" and (not v["path"] or v["path"][-1] != link):
                v["path"].append(link)
    return veh


def run_sumo(R, sumo, net, veh, seed, on, ax):
    xml, _ = R.routes_xml(veh, "sg", False)
    a, b = '<param key="w74ax" value="2.0"/>', '<param key="vissimW74" value="true"/>'
    assert a in xml and b in xml, "after.rou.xml vTypes lack the w74ax / vissimW74 params"
    xml = xml.replace(a, f'<param key="w74ax" value="{ax}"/>')
    if on:
        xml = xml.replace(b, b + '\n        <param key="vissimW74LaneChange" value="true"/>')
    tag = f"{'on' if on else 'off'}_ax{ax}_s{seed}"
    rp, fp = os.path.join(OUT, f"rou_{tag}.xml"), os.path.join(OUT, f"fcd_{tag}.xml")
    with open(rp, "w", encoding="utf-8") as fh:
        fh.write(xml)
    subprocess.run([sumo, "-n", net, "-r", rp, "-b", "0", "-e", "330", "--step-length", "0.1", "--seed", str(seed),
                    "--fcd-output", fp, "--no-step-log", "--collision.action", "warn"], capture_output=True, text=True)
    c = count_lane_changes(fcd_rows(fp))
    os.remove(fp)
    return (on, ax, seed), c


# ---------------------------------------------------------------- report
def split(c):
    return sum(n for (_, d), n in c.items() if d == "L"), sum(n for (_, d), n in c.items() if d == "R")


def per_link(c):
    out = collections.Counter()
    for (l, _), n in c.items():
        out[l] += n
    return out


def print_table(seeds, vis, sumo, links):
    keys = [(on, ax) for on in (0, 1) for ax in ("1.0", "4.0")]
    names = ["VISSIM"] + [f"{'on ' if on else 'off'} ax{ax[0]}" for on, ax in keys]
    print(f"\nWidened link(s): {', '.join(links)}   seeds: {' '.join(map(str, seeds))}\n")
    print(f"{'':36s}" + "".join(f"{n:>11s}" for n in names))
    cols = [vis] + [{s: sumo[(on, ax, s)] for s in seeds} for on, ax in keys]
    def row(label, f):
        print(f"{label:36s}" + "".join(f"{f(col):>11s}" for col in cols))
    row("total lane changes (mean/seed)", lambda col: f"{sum(sum(c.values()) for c in col.values()) / len(seeds):.1f}")
    row("total per seed " + "/".join(map(str, seeds)), lambda col: "/".join(str(sum(col[s].values())) for s in seeds))
    row("left (mean/seed)", lambda col: f"{sum(split(c)[0] for c in col.values()) / len(seeds):.1f}")
    row("right (mean/seed)", lambda col: f"{sum(split(c)[1] for c in col.values()) / len(seeds):.1f}")
    all_links = sorted({l for c in vis.values() for l, _ in c} | {l for col in cols for c in col.values() for l, _ in c},
                       key=int)
    def mae(col):
        if col is vis:
            return "-"
        e = [abs(per_link(col[s])[l] - per_link(vis[s])[l]) for s in seeds for l in all_links]
        return f"{sum(e) / len(e):.2f}"
    row(f"mean |per-link err| ({len(all_links)} links)", mae)
    for l in all_links:
        row(f"  link {l} (mean/seed)", lambda col, l=l: f"{sum(per_link(c)[l] for c in col.values()) / len(seeds):.1f}")


# ---------------------------------------------------------------- self-test
def self_test():
    # veh a: 7 lane1->2 (L) then 2->1 (R); veh b: lane 2 on link 7 then 8 (link change, not counted);
    # veh c: change before T_FIRST (30.1; not counted); veh d: two changes on link 8
    rows = [(30.1, "a", "7", 1), (30.2, "a", "7", 2), (30.3, "a", "7", 2), (30.4, "a", "7", 1),
            (30.1, "b", "7", 2), (30.2, "b", "8", 1),
            (29.9, "c", "7", 1), (30.0, "c", "7", 2),
            (30.1, "d", "8", 1), (30.2, "d", "8", 2), (30.3, "d", "8", 3)]
    c = count_lane_changes(sorted(rows, key=lambda r: r[0]))
    assert c == {("7", "L"): 1, ("7", "R"): 1, ("8", "L"): 2}, c
    assert split(c) == (3, 1) and per_link(c) == {"7": 2, "8": 2}
    with tempfile.TemporaryDirectory() as d:
        f = os.path.join(d, "fcd.xml")
        with open(f, "w") as fh:
            fh.write('<fcd-export><timestep time="30.1"><vehicle id="1" lane="7_0"/><vehicle id=":x" lane=":j_0_0"/>'
                     '<vehicle id="pt_1" lane="7_0"/></timestep><timestep time="30.2"><vehicle id="1" lane="7_1"/>'
                     '<vehicle id="pt_1" lane="7_1"/></timestep><timestep time="30.3"><vehicle id="1" lane=":j_0_0"/>'
                     '</timestep></fcd-export>')
        assert dict(count_lane_changes(fcd_rows(f))) == {("7", "L"): 1}
        v = os.path.join(d, "traj.csv")
        with open(v, "w") as fh:
            fh.write("t,veh_no,veh_type,link,lane\n30.1,1,100,7,7-1\n30.2,1,100,7,7-2\n30.1,2,300,7,7-1\n"
                     "30.2,2,300,7,7-2\n30.1,3,100,10001,10001-1\n30.2,3,100,10001,10001-2\n")
        assert dict(count_lane_changes(vissim_rows(v))) == {("7", "L"): 1}
        if os.path.isfile(INPX):  # widening on the real project copy, written to a temp file only
            h = hashlib.sha256(open(INPX, "rb").read()).hexdigest()
            out = os.path.join(d, "w.inpx")
            widen_inpx(INPX, out, ["7"])
            assert hashlib.sha256(open(INPX, "rb").read()).hexdigest() == h
            r = {l.get("no"): l for l in ET.parse(out).getroot().find("links")}
            assert len(r["7"].find("lanes")) == 2 and len(r["8"].find("lanes")) == 1
            assert len(r["10024"].find("lanes")) == 1
    print("self-test OK")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--seeds", type=int, nargs="+", default=[1, 2, 3])
    ap.add_argument("--links", nargs="+", help="link numbers to widen (default: busiest through link)")
    ap.add_argument("--nlinks", type=int, default=1, help="how many busiest links to widen when --links is absent")
    ap.add_argument("--reuse", action="store_true", help="reuse trajectories already in the output dir")
    ap.add_argument("--netconvert", default=shutil.which("netconvert"))
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()

    self_test()
    if args.self_test:
        return 0
    why = vissim_available()
    if why:
        print(f"VISSIM COM unavailable: {why}. Only the self-test ran.")
        return 3
    if not args.netconvert:
        print("netconvert not found on PATH (--netconvert).")
        return 3
    sys.path.insert(0, os.path.join(OC, "replay_nosig"))
    import run as R  # scratch replay harness, module level only defines functions/constants
    os.makedirs(OUT, exist_ok=True)

    refs = [os.path.join(OC, "vissim_ref", f"nosig_seed{s}_traj.csv") for s in (1, 2, 3)]
    links = args.links or busiest_links(refs, INPX, args.nlinks)
    if not links:
        print("no through link with incoming and outgoing connectors found")
        return 3
    log(f"widening link(s) {links}")
    orig_hash = hashlib.sha256(open(INPX, "rb").read()).hexdigest()
    work = tempfile.mkdtemp(prefix="mlc_")
    try:
        inpx = stage_project(os.path.dirname(INPX), links, work)
        net = os.path.join(OUT, "wide.net.xml")
        widen_net(args.netconvert, R.NET, net, links, work)
        sumo = os.path.join(OUT, "sumo.exe")
        shutil.copyfile(SUMO_SRC, sumo)

        vis, trajs = {}, {}
        for s in args.seeds:
            trajs[s] = os.path.join(OUT, f"wide_seed{s}_traj.csv")
            if not (args.reuse and os.path.isfile(trajs[s])):
                log(f"VISSIM seed {s} ...")
                run_vissim(inpx, s, trajs[s])
            vis[s] = count_lane_changes(vissim_rows(trajs[s]))
        bad = [s for s in args.seeds if sum(vis[s].values()) == 0]
        if bad:
            print(f"VISSIM lane-change total is 0 for seed(s) {bad} on widened link(s) {links}: no oracle. "
                  "Try --links with another link or --nlinks 2.")
            return 1

        vehs = {s: read_vissim(trajs[s]) for s in args.seeds}
        jobs = [(on, ax, s) for on in (0, 1) for ax in ("1.0", "4.0") for s in args.seeds]
        with ThreadPoolExecutor(4) as ex:
            res = dict(ex.map(lambda j: run_sumo(R, sumo, net, vehs[j[2]], j[2], j[0], j[1]), jobs))
        print_table(args.seeds, vis, res, links)
    finally:
        shutil.rmtree(work, ignore_errors=True)
        if hashlib.sha256(open(INPX, "rb").read()).hexdigest() != orig_hash:
            print(f"WARNING: {INPX} changed during the run")
            return 6
    return 0


if __name__ == "__main__":
    sys.exit(main())
