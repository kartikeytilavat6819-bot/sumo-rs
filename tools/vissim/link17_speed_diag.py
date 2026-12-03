"""Link 17 speed diagnosis (cal6, Poisson protocol). Link 17 is below 8 mph MAE in the replay protocol (3.51) but 8.53 in the
Poisson protocol (project1_calibration6.md, Bottom line). Modelled on link19_speed_diag.py, but uses the Poisson harness
of %TEMP%\\opencode\\cal6w\\pois6.py: frozen net, after.rou.xml with the four flows ended at 330 s, SUMO seeds 1-10 against VISSIM
nosig seeds 1-3 (30 pairs), window 30.1-330 s, link MAE = calibration-4 per-timestep |mean speed SUMO - VISSIM| (run6.profile/pair).
Variants run on scratch copies of the net/routes under %TEMP%\\opencode\\cal6w\\..\\link17_diag; the shared frozen net is never written.

  base       frozen net
  no-bus     base runs, SUMO pt_* vehicles and VISSIM type-300 rows dropped from the comparison (queue effect of the bus remains)
  no-cap     lanes of edge 17, connectors c17_4 / c17_7 and the junction-internal lanes :d17_* lifted to 16.11 m/s
             (the only lanes touching link 17 that carry a curve cap: c17_4 3.20, :d17_0_0 9.22)
  speed      lane 17_0 speed = mean VISSIM des_speed of non-bus vehicles seen on link 17 (seeds 1-3)
  bus-start  line-2 bus pt_2_0 departs at the VISSIM line-2 bus entry time of the paired VISSIM seed (18.6 / 18.8 / 21.6 s,
             bus_stop_timing.md); needs one run per (SUMO seed, VISSIM seed) pair = 30 runs

Output: one table (link 17 MAE mean/sd over pairs, overlapping timestep count, pooled all-link MAE = mean over pairs of mean over
links as in tab.py, which is 5.49 for base) and the mean signed difference SUMO - VISSIM by 10 s bin. PASS if some variant brings
link 17 below 8.0 with pooled MAE <= 5.49; otherwise the bins carrying the error are listed. Base must reproduce 8.53 +- 0.2.

Repro (about 60 SUMO runs, 4 in parallel):
  cd D:\\sumo-wt\\agent-w74
  python tools\\vissim\\link17_speed_diag.py --self-test
  python tools\\vissim\\link17_speed_diag.py
"""
import collections, csv, os, re, statistics as st, subprocess, sys, xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

LINK = "17"
BIN_S = 10.0
SEEDS_S, SEEDS_V = range(1, 11), (1, 2, 3)
BASE_REF, POOLED_REF, PASS_MAE = 8.53, 5.49, 8.0


def link_pair(S, V):
    """S, V: {t: mean speed}. -> (n common timesteps, MAE, [(t, S - V)]) as run6.pair does for one link."""
    c = [t for t in V if t in S]
    if not c:
        return None
    d = [(t, S[t] - V[t]) for t in c]
    return len(c), st.mean(abs(x) for _, x in d), d


def bin_of(t, t0=30.0):
    return t0 + int((t - t0 + 1e-6) // BIN_S) * BIN_S


def self_test():
    S = {30.1: 10.0, 30.2: 20.0, 45.0: 30.0, 99.0: 1.0}
    V = {30.1: 12.0, 30.2: 15.0, 45.0: 30.0}
    n, m, d = link_pair(S, V)
    assert n == 3 and abs(m - (2 + 5 + 0) / 3) < 1e-12, (n, m)
    assert [x for _, x in d] == [-2.0, 5.0, 0.0] and link_pair(S, {5.0: 1.0}) is None
    assert bin_of(30.1) == 30.0 and bin_of(39.9) == 30.0 and bin_of(40.0) == 40.0 and bin_of(330.0) == 330.0
    print("self-test ok")


if "--self-test" in sys.argv:
    self_test(); sys.exit(0)

sys.path.insert(0, os.path.join(os.environ["TEMP"], "opencode", "cal6w"))
import run6 as R

SCR = os.path.join(R.OC, "link17_diag")
os.makedirs(SCR, exist_ok=True)
ROU = R.AFTER.replace('end="60"', 'end="330"')
assert ROU.count('end="330"') == 4
VIS = {s: R.read_vissim(s) for s in SEEDS_V}
BUS = {s: {k for k, v in VIS[s][0].items() if v["type"] == "300"} for s in SEEDS_V}
VP = {s: R.profile(VIS[s][1])[0] for s in SEEDS_V}
VP_NB = {s: R.profile([r for r in VIS[s][1] if r[1] not in BUS[s]])[0] for s in SEEDS_V}
BUS_ENTRY = {s: [v["entry"] for k, v in VIS[s][0].items() if v["type"] == "300" and v["elink"] == "5"] for s in SEEDS_V}
assert all(len(BUS_ENTRY[s]) == 1 for s in SEEDS_V), BUS_ENTRY


def vis_des_speed():
    des = [float(r["des_speed"]) for s in SEEDS_V
           for r in csv.DictReader(open(R.OC + rf"\vissim_ref\nosig_seed{s}_traj.csv", encoding="utf-8"))
           if r["link"] == LINK and r["veh_type"] != "300"]
    return st.mean(des), len(des)


def make_net(tag):
    """scratch net path for tag (base = frozen net)."""
    if tag not in ("no-cap", "speed"):
        return R.NET
    src = open(R.NET, encoding="utf-8").read()
    if tag == "no-cap":
        pat = r'(<lane id="(?:17|c17_4|c17_7|:d17_\d+)_0" index="0" speed=")([0-9.]+)(")'
        src, n = re.subn(pat, lambda m: m.group(1) + "16.11" + m.group(3), src)
        assert n == 5, n  # 17_0, c17_4_0, c17_7_0, :d17_0_0, :d17_1_0
    else:
        mph, cnt = vis_des_speed()
        v = mph / R.MPH
        print(f"link {LINK}: mean VISSIM des_speed {mph:.2f} mph = {v:.3f} m/s over {cnt} samples (non-bus)")
        old = '<lane id="17_0" index="0" speed="16.11"'
        assert old in src
        src = src.replace(old, f'<lane id="17_0" index="0" speed="{v:.2f}"')
    p = os.path.join(SCR, f"net_{tag}.xml")
    open(p, "w", encoding="utf-8").write(src)
    return p


def run(tag, net, seed, bus_seed=None):
    """one SUMO run -> rows [(t, id, link, mph)]. bus_seed: shift pt_2_0 to that VISSIM seed's bus entry time."""
    suf = f"{tag}_s{seed}" + (f"_v{bus_seed}" if bus_seed else "")
    rp, fp = os.path.join(SCR, f"rou_{suf}.xml"), os.path.join(SCR, f"fcd_{suf}.xml")
    rou = ROU
    if bus_seed:
        i = rou.index('id="pt_2_0"')
        j = rou.index('depart="20.0"', i)
        assert j - i < 80
        rou = rou[:j] + f'depart="{BUS_ENTRY[bus_seed][0]:.1f}"' + rou[j + len('depart="20.0"'):]
    open(rp, "w", encoding="utf-8").write(rou)
    p = subprocess.run([R.SUMO, "-n", net, "-r", rp, "-b", "0", "-e", "330", "--step-length", "0.1", "--seed", str(seed),
                        "--fcd-output", fp, "--no-step-log", "--collision.action", "warn"], capture_output=True, text=True)
    assert p.returncode == 0, p.stderr[-500:]
    rows = []
    for ts in ET.parse(fp).getroot().iter("timestep"):
        t = round(float(ts.get("time")), 1)
        for v in ts.iter("vehicle"):
            lane = v.get("lane")
            link = "int" if lane.startswith(":") else lane.rsplit("_", 1)[0]
            rows.append((t, v.get("id"), link, float(v.get("speed")) * R.MPH))
    os.remove(fp); os.remove(rp)
    return rows


def evaluate(rows, vseed, nobus=False):
    """-> (link 17 (n, mae, diffs) or None, mean over links of link MAE) for one SUMO run vs one VISSIM seed."""
    if nobus:
        rows = [r for r in rows if not r[1].startswith("pt_")]
    S = R.profile(rows)[0]
    V = VP_NB[vseed] if nobus else VP[vseed]
    pr = R.pair(S, V)
    l17 = link_pair(S[LINK]["ts"], V[LINK]["ts"]) if LINK in S and LINK in V else None
    if l17:
        assert abs(l17[1] - pr[LINK][1]) < 1e-9 and l17[0] == pr[LINK][0]
    return l17, st.mean(x[1] for x in pr.values())


def summarize(pairs):
    """pairs: [(l17, pooled)] -> dict of table fields."""
    l17 = [p[0] for p in pairs if p[0]]
    maes = [p[0][1] for p in pairs if p[0]]
    bins = collections.defaultdict(list)
    for p in l17:
        for t, d in p[2]:
            bins[bin_of(t)].append(d)
    return dict(mae=st.mean(maes), sd=st.stdev(maes), pairs=len(maes), n=sum(p[0] for p in l17),
                pooled=st.mean(p[1] for p in pairs), bins={b: (st.mean(d), len(d)) for b, d in sorted(bins.items())})


def main():
    nets = {t: make_net(t) for t in ("base", "no-cap", "speed")}
    jobs = [(t, nets[t], s, None) for t in nets for s in SEEDS_S]
    jobs += [("bus-start", nets["base"], s, v) for s in SEEDS_S for v in SEEDS_V]
    with ThreadPoolExecutor(4) as ex:
        res = dict(zip([(j[0], j[2], j[3]) for j in jobs], ex.map(lambda a: run(*a), jobs)))
    out = {}
    for t in nets:
        out[t] = summarize([evaluate(res[(t, s, None)], v) for s in SEEDS_S for v in SEEDS_V])
    out["no-bus"] = summarize([evaluate(res[("base", s, None)], v, nobus=True) for s in SEEDS_S for v in SEEDS_V])
    out["bus-start"] = summarize([evaluate(res[("bus-start", s, v)], v) for s in SEEDS_S for v in SEEDS_V])
    order = ["base", "no-bus", "no-cap", "speed", "bus-start"]
    print(f"\nlink {LINK} speed diagnosis, Poisson protocol, SUMO seeds 1-10 x VISSIM seeds 1-3, window {R.T0}-{R.T1} s")
    print(f"{'variant':10s} {'MAE mph':>8s} {'sd':>6s} {'pairs':>5s} {'overlap n':>10s} {'pooled MAE':>11s}")
    for t in order:
        o = out[t]
        print(f"{t:10s} {o['mae']:8.2f} {o['sd']:6.2f} {o['pairs']:5d} {o['n']:10d} {o['pooled']:11.2f}")
    print("\nmean signed difference SUMO - VISSIM on link 17 [mph] by 10 s bin (n = common timestep-pairs):")
    bins = sorted(set(b for t in order for b in out[t]["bins"]))
    print(f"{'bin s':>9s} " + " ".join(f"{t:>14s}" for t in order))
    for b in bins:
        cell = lambda t: (f"{out[t]['bins'][b][0]:+8.2f} ({out[t]['bins'][b][1]:4d})" if b in out[t]["bins"] else " " * 14)
        print(f"{b:4.0f}-{b + BIN_S:3.0f} " + " ".join(cell(t) for t in order))
    base = out["base"]
    print(f"\nbase MAE {base['mae']:.2f} (expected {BASE_REF} +- 0.2): {'reproduced' if abs(base['mae'] - BASE_REF) <= 0.2 else 'NOT reproduced'}")
    best = min(order[1:], key=lambda t: out[t]["mae"])
    print(f"largest drop: {best} ({base['mae']:.2f} -> {out[best]['mae']:.2f}, {out[best]['mae'] - base['mae']:+.2f}; pooled {out[best]['pooled']:.2f})")
    ok = [t for t in order[1:] if out[t]["mae"] < PASS_MAE and out[t]["pooled"] <= POOLED_REF]
    if ok:
        print(f"PASS: {', '.join(ok)} bring link {LINK} below {PASS_MAE} with pooled MAE <= {POOLED_REF}")
    else:
        print(f"FAIL: no variant brings link {LINK} below {PASS_MAE} with pooled MAE <= {POOLED_REF}. Bins carrying the error "
              f"(base, by |mean signed diff| x n):")
        for b, (m, n) in sorted(base["bins"].items(), key=lambda kv: -abs(kv[1][0]) * kv[1][1])[:5]:
            print(f"  {b:.0f}-{b + BIN_S:.0f} s: {m:+.2f} mph over {n} pairs")


if __name__ == "__main__":
    main()
