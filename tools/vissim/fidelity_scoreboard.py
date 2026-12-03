"""One-table fidelity scoreboard: VISSIM nosig seeds 1-3 vs the SUMO cal6 replay (window 30.1-330 s).

Imports (does not copy) the existing scripts: free_speed_ks (KS, replay rows), accel_profile_oracle (accel bins),
ttc_distribution (TTC), lc_count_vs_vissim (VISSIM lane changes), entry_count_check (entry counts), cal6_attribution
(pooled MAE) and the cal6 harness run6.py (profile/pair/read_vissim). SUMO side:
  * pooled MAE, lane changes, link-5 entries/headways, collisions: cal6 Poisson protocol (frozen after.rou.xml with
    end=330, frozen sumo.exe + net, seeds 1-10; MAE paired against VISSIM seeds 1-3 as pois6.py does);
  * free-speed KS, accel bins, TTC: VISSIM-departure replay (secure-gap vTypes), seeds 1-3, as in those scripts.
Lane changes = same-link lane index changes of non-bus vehicles (internal/connector lanes excluded on both sides),
scaled x300/330 from the 330 s run. Tolerances are in the table; FAIL on NaN.

  python tools/vissim/fidelity_scoreboard.py [--json out.json] [--sumo sumo.exe] [--self-test]
  exit code 1 if any row FAILs.

Printed table (full run, ~25 s, exit code 1 because of the FAIL rows; pooled MAE 5.49 and accel 3/5 as in the reports):

metric                             VISSIM      SUMO    tolerance                   status
pooled link MAE [mph]              0           5.49    <= 5.8                      PASS  
free-speed KS (worst type D)       0           0.461   < 0.2                       FAIL  
accel p95 bins within 25 % (of 5)  5/5         3/5     >= 4/5                      FAIL  
TTC p5 SUMO/VISSIM ratio           15.52 s     7.92 s  ratio 0.5-2.0 (got 0.51)    PASS  
entry-headway sd, link 5 [s]       9.22        6.67    |S/V-1| <= 0.25 (got 0.72)  FAIL  
entries per link-5 seed            32.3 +-6.7  38.2    |diff| <= 1 sd of VISSIM    PASS  
lane changes per 300 s             0.0         0.0     ratio 0.5-2.0 (got 1.00)    PASS  
collision count (10 seeds)         0           0       == 0                        PASS  
SCOREBOARD: 5/8
"""
import argparse, collections, json, math, os, re, statistics as st, subprocess, sys, tempfile
import xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
NAN = float("nan")
MAE_MAX = 5.8      # cal6 reproduction band upper end (cal6_attribution.py: 5.2-5.8)
KS_MAX = 0.2       # free_speed_ks.PASS_D
TTC_BAND = (0.5, 2.0)
HW_SD_BAND = 0.25  # |SUMO/VISSIM - 1|
LC_BAND = (0.5, 2.0)


# ---- verdict helpers (pure, used by the self-test) -----------------------------------------------------------------
def ok_max(x, lim):
    return not math.isnan(x) and x <= lim


def ok_band(x, lo, hi):
    return not math.isnan(x) and lo <= x <= hi


def ok_min(x, lim):
    return not math.isnan(x) and x >= lim


def row(name, v, s, tol, ok):
    return dict(metric=name, vissim=v, sumo=s, tolerance=tol, status="PASS" if ok else "FAIL")


def fmt(x, p=2):
    return "-" if x is None else (f"{x:.{p}f}" if isinstance(x, float) else str(x))


def render(rows):
    w = [max(len(str(r[k])) for r in rows + [dict(metric="metric", vissim="VISSIM", sumo="SUMO", tolerance="tolerance", status="status")])
         for k in ("metric", "vissim", "sumo", "tolerance", "status")]
    ks = ("metric", "vissim", "sumo", "tolerance", "status")
    lines = ["  ".join(h.ljust(n) for h, n in zip(("metric", "VISSIM", "SUMO", "tolerance", "status"), w))]
    lines += ["  ".join(str(r[k]).ljust(n) for k, n in zip(ks, w)) for r in rows]
    n_pass = sum(r["status"] == "PASS" for r in rows)
    return "\n".join(lines), n_pass, len(rows)


def self_test():
    assert ok_max(5.49, MAE_MAX) and not ok_max(5.9, MAE_MAX) and not ok_max(NAN, MAE_MAX)
    assert ok_band(1.0, *TTC_BAND) and not ok_band(2.5, *TTC_BAND) and not ok_band(NAN, *TTC_BAND)
    assert ok_min(4, 4) and not ok_min(3, 4)
    rows = [row("a", "1", "1", "x", True), row("b", "1", "9", "x", False), row("c", "-", "nan", "x", ok_max(NAN, 1))]
    txt, p, n = render(rows)
    assert (p, n) == (1, 3) and "FAIL" in txt and txt.count("PASS") == 1, txt
    # headway helper: gaps of sorted departs; sd of [1,3] = sqrt(2)
    assert abs(headway_sd([[0.0, 1.0, 4.0]]) - math.sqrt(2)) < 1e-9
    assert math.isnan(headway_sd([[1.0]]))
    # lane-change counter: bus ignored, internal lane ignored, lane switch on same edge counted once
    ts = [("a", "e1_0"), ("a", "e1_1"), ("a", ":n_0"), ("a", "e2_0"), ("pt_1", "e1_0"), ("pt_1", "e1_1")]
    assert lane_changes(ts) == 1, lane_changes(ts)
    print("self-test PASS")
    return 0


def headway_sd(groups):
    """sd of consecutive depart/entry-time gaps, pooled over groups (one sorted list per seed)."""
    gaps = [b - a for g in groups for a, b in zip(sorted(g), sorted(g)[1:])]
    return st.stdev(gaps) if len(gaps) > 1 else NAN


def lane_changes(seq):
    """seq: [(vid, lane_id)] in time order -> number of lane-index changes on the same non-internal edge (pt_* ignored)."""
    last, n = {}, 0
    for vid, lane in seq:
        if vid.startswith("pt_"):
            continue
        e, i = lane.rsplit("_", 1)
        if vid in last and last[vid][0] == e and last[vid][1] != i and not e.startswith(":"):
            n += 1
        last[vid] = (e, i)
    return n


# ---- SUMO runs -----------------------------------------------------------------------------------------------------
def poisson_seed(seed, R6, rou, d, VP):
    """one cal6 Poisson run -> dict(pair per VISSIM seed, collisions, lc, n5, departs5)."""
    rp, fp, tp = (os.path.join(d, f"{k}_s{seed}.xml") for k in ("rou", "fcd", "trip"))
    open(rp, "w", encoding="utf-8").write(rou)
    p = subprocess.run([R6.SUMO, "-n", R6.NET, "-r", rp, "-b", "0", "-e", "330", "--step-length", "0.1", "--seed", str(seed),
                        "--fcd-output", fp, "--tripinfo-output", tp, "--tripinfo-output.write-unfinished",
                        "--no-step-log", "--collision.action", "warn"], capture_output=True, text=True)
    rows, seq = [], []
    for ts in ET.parse(fp).getroot().iter("timestep"):
        t = round(float(ts.get("time")), 1)
        for v in ts.iter("vehicle"):
            lane = v.get("lane")
            rows.append((t, v.get("id"), "int" if lane.startswith(":") else lane.rsplit("_", 1)[0], float(v.get("speed")) * R6.MPH))
            seq.append((v.get("id"), lane))
    os.remove(fp)
    links, _ = R6.profile(rows)
    dep = sorted(float(t.get("depart")) for t in ET.parse(tp).getroot().iter("tripinfo")
                 if t.get("id").startswith("flow_5.") and R6.T0 <= float(t.get("depart")) <= R6.T1)
    return dict(pairs=[R6.pair(links, VP[v]) for v in VP], collisions=sum("ollision" in x for x in p.stderr.splitlines()),
                lc=lane_changes(seq), n5=len(dep), dep5=dep)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--json")
    ap.add_argument("--sumo", default=None, help="sumo.exe for the free-speed/accel replay (default: free_speed_ks.SUMO_DEFAULT)")
    a = ap.parse_args()
    if a.self_test:
        sys.exit(self_test())

    import free_speed_ks as F, accel_profile_oracle as A, entry_count_check as E, cal6_attribution as C
    argv, sys.argv = sys.argv, sys.argv[:1]  # ttc_distribution exits on '--self-test' in argv at import time
    import lc_count_vs_vissim as LC            # puts replay_nosig run.py on sys.path as module `run`
    import ttc_distribution as T               # imports cal6w/run6.py
    sys.argv = argv
    R6, RR = T.R, LC.R
    sumo = a.sumo or F.SUMO_DEFAULT
    d = tempfile.mkdtemp(prefix="fidelity_")
    seeds3 = (1, 2, 3)
    VIS = {s: R6.read_vissim(s) for s in seeds3}
    VP = {s: R6.profile(VIS[s][1])[0] for s in seeds3}
    rou = open(os.path.join(R6.FZ, "after.rou.xml"), encoding="utf-8").read().replace('end="60"', 'end="330"')

    with ThreadPoolExecutor(4) as ex:
        pois = list(ex.map(lambda s: poisson_seed(s, R6, rou, d, VP), range(1, 11)))
        ttc_s = list(ex.map(lambda s: T.sumo_recs(s, VIS[s][0]), seeds3))
    rows = []

    # 1. pooled link MAE
    mae = C.pooled_mae([p for r in pois for p in r["pairs"]])
    rows.append(row("pooled link MAE [mph]", "0", fmt(mae), f"<= {MAE_MAX}", ok_max(mae, MAE_MAX)))

    # 2./3. free-speed KS + accel bins on the VISSIM-departure replay
    length = F.lane_lengths()
    Vf, Sf, Va, Sa = collections.defaultdict(list), collections.defaultdict(list), [], []
    for s in seeds3:
        vr, sr = F.vissim_rows(s), F.sumo_rows(s, RR, sumo, d)
        for vt, xs in F.free_samples(vr, length).items():
            Vf[vt] += xs
        for vt, xs in F.free_samples(sr, length).items():
            Sf[vt] += xs
        Va += A.accel_samples(vr)
        Sa += A.accel_samples(sr)
    ks = max((F.ks_2samp(Vf[t], Sf[t]) for t in F.TYPES), default=NAN)
    rows.append(row("free-speed KS (worst type D)", "0", fmt(ks, 3), f"< {KS_MAX}", ks < KS_MAX))
    nb = 0
    for i in range(len(A.BINS)):
        pv = A.stats([x for b, _, x in Va if b == i])[1]
        ps = A.stats([x for b, _, x in Sa if b == i])[1]
        r = ps / pv if pv and not math.isnan(pv) and not math.isnan(ps) else NAN
        nb += abs(r - 1) <= A.TOL
    rows.append(row("accel p95 bins within 25 % (of 5)", "5/5", f"{nb}/5", f">= {A.NEED}/5", ok_min(nb, A.NEED)))

    # 4. TTC p5 ratio
    sv = T.stats([r for s in seeds3 for r in T.vissim_recs(s)])
    ss = T.stats([r for rs in ttc_s for r in rs])
    ratio = ss["p5"] / sv["p5"] if sv["p5"] else NAN
    rows.append(row("TTC p5 SUMO/VISSIM ratio", fmt(sv["p5"]) + " s", fmt(ss["p5"]) + " s",
                    f"ratio {TTC_BAND[0]}-{TTC_BAND[1]} (got {fmt(ratio)})", ok_band(ratio, *TTC_BAND)))

    # 5./7. link-5 entries and entry-headway sd (VISSIM: entry_time of non-bus vehicles entering on link 5)
    ent5 = [sorted(v["entry"] for v in VIS[s][0].values() if v["type"] != "300" and v["elink"] == "5"
                   and R6.T0 <= v["entry"] <= R6.T1) for s in seeds3]
    hv, hs = headway_sd(ent5), headway_sd([r["dep5"] for r in pois])
    hr = hs / hv if hv else NAN
    rows.append(row("entry-headway sd, link 5 [s]", fmt(hv), fmt(hs), f"|S/V-1| <= {HW_SD_BAND} (got {fmt(hr)})",
                    not math.isnan(hr) and abs(hr - 1) <= HW_SD_BAND))
    nv = [len(e) for e in ent5]
    ns = [r["n5"] for r in pois]
    sdv = st.stdev(nv) if len(nv) > 1 else 0.0
    rows.append(row("entries per link-5 seed", f"{st.mean(nv):.1f} +-{sdv:.1f}", f"{st.mean(ns):.1f}",
                    "|diff| <= 1 sd of VISSIM", abs(st.mean(ns) - st.mean(nv)) <= sdv))

    # 6. lane changes per 300 s (same-link, non-bus, connectors excluded)
    lv = st.mean(sum(n for (l, _), n in LC.count_vissim(s).items() if l != "int") for s in seeds3) * 300 / 330
    ls = st.mean(r["lc"] for r in pois) * 300 / 330
    lr = ls / lv if lv else (1.0 if ls == 0 else NAN)  # 0 vs 0 = agreement (the nosig net is single-lane)
    rows.append(row("lane changes per 300 s", fmt(lv, 1), fmt(ls, 1), f"ratio {LC_BAND[0]}-{LC_BAND[1]} (got {fmt(lr)})",
                    ok_band(lr, *LC_BAND)))

    # 8. collisions (sum over the 10 Poisson seeds)
    col = sum(r["collisions"] for r in pois)
    rows.append(row("collision count (10 seeds)", "0", str(col), "== 0", col == 0))

    txt, n_pass, n = render(rows)
    print(txt)
    print(f"SCOREBOARD: {n_pass}/{n}")
    if a.json:
        json.dump(rows, open(a.json, "w"), indent=1)
    sys.exit(0 if n_pass == n else 1)


if __name__ == "__main__":
    main()
