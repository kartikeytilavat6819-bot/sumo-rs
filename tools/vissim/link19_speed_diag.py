"""Link 19 speed regression diagnosis (cal6). Reuses %TEMP%\\opencode\\cal6w\\run6.py (replay of VISSIM nosig seeds 1-3,
frozen net/sumo.exe, calibration-4 link MAE = per-timestep |mean speed SUMO - VISSIM|). Variants run on a scratch copy of the net.

  base     frozen net
  no-cap   every lane with speed < 16.11 (junction / connector curve caps) set to 16.11 (frozen net has no c*_19 edge;
           the connector into 19 is internal lane :8_1_0, already 16.11, so this tests the caps globally)
  no-bus   base run, SUMO pt_* vehicles and VISSIM type-300 rows dropped from the comparison
  speed    lane 19_0 speed = mean VISSIM des_speed of vehicles seen on link 19 (seeds 1-3)

Usage: python link19_speed_diag.py [--self-test]
"""
import collections, csv, os, shutil, statistics as st, subprocess, sys, xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

BIN, THRESH, LINK, EDGE = 5.0, 5.0, "19", "19"


def bin_profile(samples):
    """samples: [(seed, pos_m, speed)] -> {bin_start_m: {seed: mean speed}} using BIN-metre bins."""
    acc = collections.defaultdict(lambda: collections.defaultdict(list))
    for s, p, v in samples:
        acc[int(p // BIN) * BIN][s].append(v)
    return {b: {s: sum(x) / len(x) for s, x in d.items()} for b, d in acc.items()}


def first_divergent(sumo, vis, thresh=THRESH):
    """first bin (m) where the mean over seeds of |bin mean SUMO - bin mean VISSIM| > thresh, else None."""
    for b in sorted(set(sumo) & set(vis)):
        d = [abs(sumo[b][s] - vis[b][s]) for s in set(sumo[b]) & set(vis[b])]
        if d and sum(d) / len(d) > thresh:
            return b
    return None


def self_test():
    sm = [(1, 1.0, 10), (1, 4.0, 20), (1, 6.0, 10), (2, 6.0, 10), (1, 11.0, 30)]
    vs = [(1, 2.0, 12), (1, 7.0, 20), (2, 7.0, 20), (1, 12.0, 30)]
    a, b = bin_profile(sm), bin_profile(vs)
    assert a[0.0] == {1: 15.0} and a[5.0] == {1: 10.0, 2: 10.0} and a[10.0] == {1: 30.0}, a
    assert first_divergent(a, b) == 5.0       # bin 0: |15-12|=3 ok; bin 5: |10-20|=10 > 5
    assert first_divergent(a, bin_profile([(1, 2.0, 12), (1, 7.0, 12), (1, 12.0, 30)])) is None
    print("self-test ok")


if "--self-test" in sys.argv:
    self_test(); sys.exit(0)

sys.path.insert(0, os.path.join(os.environ["TEMP"], "opencode", "cal6w"))
import run6 as R

SCR = os.path.join(R.OC, "link19_diag")  # scratch; the shared frozen/ net and runs/ are never written
os.makedirs(SCR, exist_ok=True)
VIS = {s: R.read_vissim(s) for s in (1, 2, 3)}
VP = {s: R.profile(VIS[s][1])[0] for s in VIS}


def make_net(tag):
    src = open(R.NET, encoding="utf-8").read()
    if tag == "no-cap":
        import re
        src = re.sub(r'(<lane [^>]*?speed=")([0-9.]+)(")', lambda m: m.group(1) + ("16.11" if float(m.group(2)) < 16.11 else m.group(2)) + m.group(3), src)
    elif tag == "speed":
        des = [float(r["des_speed"]) for s in (1, 2, 3) for r in csv.DictReader(open(R.OC + rf"\vissim_ref\nosig_seed{s}_traj.csv", encoding="utf-8")) if r["link"] == LINK]
        v = st.mean(des) / R.MPH
        print(f"link {LINK} mean VISSIM des_speed {st.mean(des):.2f} mph = {v:.3f} m/s")
        src = src.replace('<lane id="19_0" index="0" speed="16.11"', f'<lane id="19_0" index="0" speed="{v:.2f}"')
        assert f'speed="{v:.2f}"' in src
    p = os.path.join(SCR, f"net_{tag}.xml")
    open(p, "w", encoding="utf-8").write(src)
    return p


def run(tag, seed):
    net = make_net(tag) if tag != "base" else R.NET
    rp, fp = os.path.join(SCR, f"rou_{tag}_s{seed}.xml"), os.path.join(SCR, f"fcd_{tag}_s{seed}.xml")
    open(rp, "w", encoding="utf-8").write(R.routes_xml(VIS[seed][0], "sg", False)[0])
    subprocess.run([R.SUMO, "-n", net, "-r", rp, "-b", "0", "-e", "330", "--step-length", "0.1", "--seed", str(seed),
                    "--fcd-output", fp, "--no-step-log", "--collision.action", "warn"], capture_output=True, text=True)
    rows, pos = [], []
    for ts in ET.parse(fp).getroot().iter("timestep"):
        t = round(float(ts.get("time")), 1)
        for v in ts.iter("vehicle"):
            lane = v.get("lane"); link = "int" if lane.startswith(":") else lane.rsplit("_", 1)[0]
            rows.append((t, v.get("id"), link, float(v.get("speed")) * R.MPH))
            if link == EDGE and R.T0 - 1e-6 <= t <= R.T1 + 1e-6:
                pos.append((seed, float(v.get("pos")), float(v.get("speed")) * R.MPH, v.get("id")))
    os.remove(fp)
    return rows, pos


def mae(rows_by_seed, nobus=False):
    n = tot = 0
    for s, rows in rows_by_seed.items():
        if nobus:
            rows = [r for r in rows if not r[1].startswith("pt_")]
        vp = VP[s]
        if nobus:
            bus = {k for k, v in VIS[s][0].items() if v["type"] == "300"}
            vp = R.profile([r for r in VIS[s][1] if r[1] not in bus])[0]
        c, m = R.pair(R.profile(rows)[0], vp).get(LINK, (0, 0.0))
        n += c; tot += c * m
    return tot / n if n else float("nan")


if __name__ == "__main__":
    tags = ["base", "no-cap", "speed"]
    jobs = [(t, s) for t in tags for s in (1, 2, 3)]
    for t in tags[1:]:
        make_net(t)  # sequential: the "speed" variant prints its value once
    with ThreadPoolExecutor(4) as ex:
        res = dict(zip(jobs, ex.map(lambda a: run(*a), jobs)))
    out = {t: mae({s: res[(t, s)][0] for s in (1, 2, 3)}, nobus=False) for t in tags}
    out["no-bus"] = mae({s: res[("base", s)][0] for s in (1, 2, 3)}, nobus=True)
    vis = [(s, float(r["pos"]), float(r["speed"])) for s in (1, 2, 3)
           for r in csv.DictReader(open(R.OC + rf"\vissim_ref\nosig_seed{s}_traj.csv", encoding="utf-8"))
           if r["link"] == LINK and r["veh_type"] != "300"]
    sm = [(s, p, v) for t in ("base",) for s in (1, 2, 3) for (_, p, v, _i) in res[(t, s)][1] if not _i.startswith("pt_")]
    sb, vb = bin_profile(sm), bin_profile(vis)
    print(f"bin profile link {LINK} (m: SUMO/VISSIM mean mph, seed-mean):")
    for b in sorted(set(sb) | set(vb)):
        f = lambda d: f"{st.mean(d[b].values()):5.1f}" if b in d else "  -  "
        print(f"  {b:5.0f}: {f(sb)} / {f(vb)}")
    print(f"SUMO edge {EDGE} samples pos max {max(p for _, p, _ in sm):.1f} m; VISSIM link {LINK} pos max {max(p for _, p, _ in vis):.1f} m")
    print(f"link 19 MAE: base {out['base']:.2f} | no-cap {out['no-cap']:.2f} | no-bus {out['no-bus']:.2f} | speed {out['speed']:.2f}")
    fd = first_divergent(sb, vb)
    print(f"first divergent bin: {fd if fd is None else int(fd)} m")
