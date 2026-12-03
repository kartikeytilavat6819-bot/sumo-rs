"""W74 parameter sweep (w74ax x w74bxAdd) on the calibration-6 Poisson protocol (project1_calibration6.md).

Scenario = build_scenario.py output (net + Project1 routes, flows stretched to end=330), secure-gap vTypes, SUMO seeds 1-10
vs VISSIM nosig seeds 1-3, window 30.1-330 s, calibration-4 profile()/pair() link MAE.  sumo.exe is copied to a scratch dir, not rebuilt.

  python tools/vissim/w74_param_sweep_truescale.py            # 9 cells x 10 seeds
  python tools/vissim/w74_param_sweep_truescale.py --self-test
"""
import argparse, collections, csv, itertools, os, re, shutil, statistics as st, subprocess, sys
import xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

MPH = 2.2369362920544
T = os.environ.get("TEMP", ".")
OC = os.path.join(T, "opencode")
SCRATCH = os.path.join(OC, "w74sweep")
SRC_EXE = r"C:\Users\karti\sumo-rs-target\debug\sumo.exe"
DEF_NET = os.path.join(OC, "cal6w", "frozen", "net.xml")
DEF_ROU = os.path.join(OC, "cal6w", "frozen", "after.rou.xml")
T0, T1 = 30.1, 330.0
BASE_MAE, BASE_SD = 5.49, 0.75  # calibration 6 pooled mean / sd over seed means
AX, ADD = (1, 2, 4), (0, 2, 4)


# ---- calibration-4 metric (verbatim from cal6w/run6.py) ----
def profile(rows):
    sp = collections.defaultdict(lambda: collections.defaultdict(list))
    vehs = collections.defaultdict(set); first = {}; last = {}
    for t, vid, l, s in rows:
        first.setdefault(vid, t); last[vid] = t
        if T0 - 1e-6 <= t <= T1 + 1e-6:
            sp[l][t].append(s); vehs[l].add(vid)
    links = {}
    for l, d in sp.items():
        allv = [x for xs in d.values() for x in xs]
        links[l] = dict(ts={t: sum(x) / len(x) for t, x in d.items()}, mean=st.mean(allv), vs=len(allv) / 10,
                        n=len(vehs[l]), stop=sum(x < 0.5 for x in allv) / len(allv))
    return links


def pair(S, V):
    out = {}
    for l in set(S) & set(V):
        if l == "int": continue
        c = [t for t in V[l]["ts"] if t in S[l]["ts"]]
        if c:
            out[l] = (len(c), st.mean(abs(S[l]["ts"][t] - V[l]["ts"][t]) for t in c))
    return out
# ----


def pair_mae(S, V):
    """Mean over links of the per-link MAE of one SUMO/VISSIM pair (the pooled-MAE unit of calibration 6)."""
    return st.mean(m for _, m in pair(S, V).values())


def read_vissim(seed):
    rows = []
    for r in csv.DictReader(open(os.path.join(OC, "vissim_ref", f"nosig_seed{seed}_traj.csv"), encoding="utf-8")):
        link = "int" if int(r["link"]) >= 10000 else r["link"]
        rows.append((round(float(r["t"]), 1), r["veh_no"], link, float(r["speed"])))
    return rows


def run_seed(a):
    seed, rou, tag, net, sumo, vp = a
    d = os.path.join(SCRATCH, "runs"); os.makedirs(d, exist_ok=True)
    rp, fp = os.path.join(d, f"{tag}_s{seed}.rou.xml"), os.path.join(d, f"{tag}_s{seed}.fcd.xml")
    open(rp, "w", encoding="utf-8").write(rou)
    p = subprocess.run([sumo, "-n", net, "-r", rp, "-b", "0", "-e", "330", "--step-length", "0.1", "--seed", str(seed),
                        "--fcd-output", fp, "--no-step-log", "--collision.action", "warn"], capture_output=True, text=True)
    w = p.stderr.splitlines()
    rows = []
    for ts in ET.parse(fp).getroot().iter("timestep"):
        t = round(float(ts.get("time")), 1)
        for v in ts.iter("vehicle"):
            lane = v.get("lane"); link = "int" if lane.startswith(":") else lane.rsplit("_", 1)[0]
            rows.append((t, v.get("id"), link, float(v.get("speed")) * MPH))
    os.remove(fp)
    links = profile(rows)
    mae = st.mean(pair_mae(links, vp[v]) for v in vp)  # seed mean over the 3 VISSIM seeds
    return mae, sum("ollision" in x for x in w), sum("emergency braking" in x for x in w)


def with_params(rou, ax, add):
    rou, n1 = re.subn(r'(key="w74ax" value=")[^"]*', r"\g<1>%s" % ax, rou)
    rou, n2 = re.subn(r'(key="w74bxAdd" value=")[^"]*', r"\g<1>%s" % add, rou)
    assert n1 == n2 and n1 > 0, "no W74 vTypes in the route file"
    return rou


def sweep(net, rou_path, jobs):
    rou = open(rou_path, encoding="utf-8").read()
    assert rou.count('end="60"') == 4, "expected 4 input flows with end=60"
    rou = rou.replace('end="60"', 'end="330"')
    os.makedirs(SCRATCH, exist_ok=True)
    sumo = os.path.join(SCRATCH, "sumo.exe")
    if not os.path.exists(sumo): shutil.copy(SRC_EXE, sumo)
    vp = {s: profile(read_vissim(s)) for s in (1, 2, 3)}
    res = {}
    with ThreadPoolExecutor(jobs) as ex:
        for ax, add in itertools.product(AX, ADD):
            r = rou if (ax, add) == (None, None) else with_params(rou, ax, add)
            out = list(ex.map(run_seed, [(s, r, f"a{ax}b{add}", net, sumo, vp) for s in range(1, 11)]))
            res[(ax, add)] = out
            print(f"cell ax={ax} add={add} done", file=sys.stderr, flush=True)
    return res


def report(res):
    print("w74ax  w74bxAdd  MAE[mph]  sd(seeds)  collisions  emerg.brakes")
    cells = {}
    for (ax, add), out in res.items():
        m = [o[0] for o in out]
        cells[(ax, add)] = st.mean(m)
        print(f"{ax:5}  {add:8}  {st.mean(m):8.2f}  {st.stdev(m):9.2f}  {sum(o[1] for o in out):10}  {sum(o[2] for o in out):12}")
    best = min(cells, key=cells.get)
    spread = max(cells.values()) - min(cells.values())
    print(f"lowest MAE: ax={best[0]} add={best[1]} at {cells[best]:.2f} mph; spread across cells {spread:.2f} mph")
    gain = BASE_MAE - cells[best]
    print(f"beats {BASE_MAE} by {gain:.2f} mph: {'YES' if gain > BASE_SD else 'NO'} (needs > seed sd {BASE_SD})")
    if spread < 0.1:
        print("W74 parameters INERT on Project1 (spread < 0.1 mph)")


def self_test():
    def tr(speeds): return [(round(0.1 * (i + 301), 1), "v", "5", s) for i, s in enumerate(speeds)]
    S = profile(tr([10.0, 12.0, 14.0])); V = profile(tr([11.0, 12.0, 17.0]))
    assert abs(pair_mae(S, V) - (1 + 0 + 3) / 3) < 1e-12
    assert pair_mae(profile(tr([5.0])), profile(tr([5.0]))) == 0
    assert 'value="4"' in with_params('<param key="w74ax" value="2.0"/><param key="w74bxAdd" value="2.0"/>', 4, 0).split("/>")[0]
    print("self-test ok")


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--net", default=DEF_NET); ap.add_argument("--rou", default=DEF_ROU)
    ap.add_argument("--jobs", type=int, default=4)
    a = ap.parse_args()
    if a.self_test: self_test()
    else: report(sweep(a.net, a.rou, a.jobs))
