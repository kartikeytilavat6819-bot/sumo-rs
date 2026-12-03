"""Near-miss (time-to-collision) distribution, VISSIM vs SUMO replay, nosig seeds 1-3, t in 30.1-330 s.

Pairs: every same-lane leader/follower pair on a real link (VISSIM link < 10000; SUMO edge without ':' / connector 'c*'),
formed per 0.1 s row by sorting the lane's vehicles by position (the next vehicle ahead is the leader), as in
follow_leader_oracle.series (gap = leader pos - leader length - follower pos; positions are front bumpers). TTC = gap /
(v_f - v_l) when v_f > v_l. SUMO side: the cal6 replay (secure-gap vTypes, frozen sumo.exe/net, run6.routes_xml) as in
link19_speed_diag.py; leader lengths from the replay vTypes (VISSIM rows use the same type lengths, bus type 300 = 12.135 m).
Prints per source: min gap, rows with TTC < 1.5 / 3 s, TTC p1/p5, per 1000 following rows, then PASS or the ratio and
the 5 worst SUMO pairs.

Usage: python ttc_distribution.py [--self-test]
"""
import collections, csv, math, os, subprocess, sys, xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

MPH_MS = 0.44704
VIS_LEN = {"100": 4.483, "190": 6.041, "200": 15.179, "300": 12.135}
DEFAULT_LEN = 5.0


def ttc(gap, vf, vl):
    """time to collision [s] or None when the follower is not closing in."""
    c = vf - vl
    return gap / c if c > 0 else None


def pairs_of_step(vehs):
    """vehs: [(lane, pos, speed, length, vid)] of one time step -> [(lane, vid_f, gap, closing)] for same-lane neighbours."""
    by = collections.defaultdict(list)
    for v in vehs:
        by[v[0]].append(v)
    out = []
    for lane, vs in by.items():
        vs.sort(key=lambda v: (v[1], v[4]))  # determinism: ties in pos broken by id
        for f, l in zip(vs, vs[1:]):
            out.append((lane, f[4], l[1] - l[3] - f[1], f[2] - l[2]))
    return out


def stats(recs):
    """recs: [(lane, t, vid, gap, closing)] -> dict(n, min_gap, t15, t3, p1, p5, ttcs)."""
    ttcs = sorted(g / c for _, _, _, g, c in recs if c > 0 and g >= 0)  # gap < 0 = overlap (lane-change/label artifact), counted in 'neg' instead
    def pct(p):
        if not ttcs:
            return float("nan")
        k = (len(ttcs) - 1) * p / 100.0
        i = int(k)
        return ttcs[i] + (ttcs[min(i + 1, len(ttcs) - 1)] - ttcs[i]) * (k - i)  # linear interpolation (numpy default)
    return dict(n=len(recs), neg=sum(r[3] < 0 for r in recs), min_gap=min((r[3] for r in recs), default=float("nan")),
                t15=sum(x < 1.5 for x in ttcs), t3=sum(x < 3.0 for x in ttcs), p1=pct(1), p5=pct(5))


def self_test():
    assert ttc(10.0, 15.0, 10.0) == 2.0 and ttc(10.0, 10.0, 10.0) is None and ttc(10.0, 9.0, 10.0) is None
    ps = pairs_of_step([("a", 50.0, 10.0, 5.0, "L"), ("a", 30.0, 15.0, 4.0, "F"), ("b", 40.0, 0.0, 4.0, "X")])
    assert ps == [("a", "F", 50.0 - 5.0 - 30.0, 5.0)], ps  # gap 15, closing 5 -> TTC 3.0
    s = stats([("a", 0, "F", 10.0, 5.0), ("a", 0, "F", 10.0, -1.0), ("a", 0, "F", 20.0, 5.0)])
    assert s["n"] == 3 and s["min_gap"] == 10.0 and s["t15"] == 0 and s["t3"] == 1, s  # TTC 2.0 and 4.0; non-closing excluded
    assert abs(stats([("a", 0, "F", 10.0, 5.0), ("a", 0, "F", 20.0, 5.0)])["p5"] - 2.1) < 1e-9
    print("self-test ok")


if "--self-test" in sys.argv:
    self_test(); sys.exit(0)

sys.path.insert(0, os.path.join(os.environ["TEMP"], "opencode", "cal6w"))
import run6 as R

SCR = os.path.join(R.OC, "ttc_distribution")
os.makedirs(SCR, exist_ok=True)
T0, T1 = R.T0, R.T1


def vissim_recs(seed):
    steps = collections.defaultdict(list)
    for r in csv.DictReader(open(R.OC + rf"\vissim_ref\nosig_seed{seed}_traj.csv", encoding="utf-8")):
        if int(r["link"]) >= 10000:
            continue
        t = round(float(r["t"]), 1)
        if T0 - 1e-6 <= t <= T1 + 1e-6:
            steps[t].append((r["lane"], float(r["pos"]), float(r["speed"]) * MPH_MS,
                             VIS_LEN.get(r["veh_type"], DEFAULT_LEN), r["veh_no"]))
    return [(lane, t, f, g, c) for t in sorted(steps) for lane, f, g, c in pairs_of_step(steps[t])]


def sumo_recs(seed, veh):
    lens = {m.group(1): float(m.group(2)) for m in
            __import__("re").finditer(r'<vType id="([^"]+)"[^>]*?\blength="([^"]+)"', R.AFTER)}
    rp, fp = os.path.join(SCR, f"rou_s{seed}.xml"), os.path.join(SCR, f"fcd_s{seed}.xml")
    open(rp, "w", encoding="utf-8").write(R.routes_xml(veh, "sg", False)[0])
    subprocess.run([R.SUMO, "-n", R.NET, "-r", rp, "-b", "0", "-e", "330", "--step-length", "0.1", "--seed", str(seed),
                    "--fcd-output", fp, "--no-step-log", "--collision.action", "warn"], capture_output=True, text=True)
    out = []
    for ts in ET.parse(fp).getroot().iter("timestep"):
        t = round(float(ts.get("time")), 1)
        if not (T0 - 1e-6 <= t <= T1 + 1e-6):
            continue
        vs = []
        for v in ts.iter("vehicle"):
            lane = v.get("lane")
            if lane.startswith(":") or not lane.rsplit("_", 1)[0].isdigit():
                continue
            vs.append((lane, float(v.get("pos")), float(v.get("speed")), lens.get(v.get("type"), DEFAULT_LEN), v.get("id")))
        out += [(lane, t, f, g, c) for lane, f, g, c in pairs_of_step(vs)]
    os.remove(fp)
    return out


if __name__ == "__main__":
    seeds = (1, 2, 3)
    VIS = {s: R.read_vissim(s) for s in seeds}
    with ThreadPoolExecutor(3) as ex:
        sres = list(ex.map(lambda s: sumo_recs(s, VIS[s][0]), seeds))
    S = [(s,) + r for s, rs in zip(seeds, sres) for r in rs]            # (seed, lane, t, vid, gap, closing)
    V = [(s,) + r for s in seeds for r in vissim_recs(s)]
    sv, ss = stats([r[1:] for r in V]), stats([r[1:] for r in S])
    k = lambda d, key: 1000.0 * d[key] / d["n"] if d["n"] else float("nan")
    print(f"following rows V/S: {sv['n']}/{ss['n']}")
    print(f"min gap V/S {sv['min_gap']:.2f}/{ss['min_gap']:.2f} m; overlap rows (gap<0, excluded from TTC) V/S {sv['neg']}/{ss['neg']}")
    pos = lambda R_: min((r[4] for r in R_ if r[4] >= 0), default=float("nan"))
    print(f"min non-negative gap V/S {pos(V):.2f}/{pos(S):.2f} m")
    print(f"TTC < 1.5 s: {sv['t15']}/{ss['t15']} rows ({k(sv, 't15'):.2f}/{k(ss, 't15'):.2f} per 1000 following rows)")
    print(f"TTC < 3 s: {sv['t3']}/{ss['t3']} rows ({k(sv, 't3'):.2f}/{k(ss, 't3'):.2f} per 1000 following rows)")
    print(f"TTC p1/p5 V/S {sv['p1']:.2f}/{sv['p5']:.2f} / {ss['p1']:.2f}/{ss['p5']:.2f} s")
    kv, ks = k(sv, "t3"), k(ss, "t3")
    ratio = ks / kv if kv > 0 else (1.0 if ks == 0 else float("inf"))
    print(f"SUMO/VISSIM ratios: TTC<1.5 {k(ss,'t15')/k(sv,'t15') if k(sv,'t15') else float('nan'):.2f}, TTC<3 {ratio:.2f}, p1 {ss['p1']/sv['p1']:.2f}, p5 {ss['p5']/sv['p5']:.2f}")
    if ratio <= 2.0:
        print("PASS SUMO TTC<3s rate within 2x of VISSIM")
    else:
        print(f"FAIL SUMO/VISSIM TTC<3s rate ratio {ratio:.2f}; SUMO min gap {ss['min_gap']:.2f} m; 5 worst SUMO pairs:")
        worst = sorted((r[4] / r[5], r) for r in S if r[5] > 0 and r[4] >= 0)[:5]
        for x, (s, lane, t, vid, g, c) in worst:
            print(f"  seed {s} link {lane.rsplit('_', 1)[0]} t={t:.1f} veh {vid}: gap {g:.2f} m closing {c:.2f} m/s TTC {x:.2f} s")
