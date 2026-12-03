"""Per-link data volume behind the Project1 link-MAE (calibration 4 metric, cal6 runs).

Problem: links 15 and 22 had no overlap in any seed and links 3, 15, 19, 20 had only 4-28 overlapping pairs, so their
per-link MAE is noise and the headline means (7.25 +- 1.02, 5.49) mix links that carry almost no data.

For each link this counts (VISSIM nosig seeds 1-3 vs SUMO Poisson seeds 1-10 on the true-scale cal6 net, window 30.1-330 s):
  * vehicles that traverse it (mean per seed; distinct vehicle ids with a sample in the window),
  * 0.1 s samples (vehicle-rows),
  * overlapping time-bin pairs: bins where both sims have a vehicle on the link, summed over the 30 (SUMO seed, VISSIM
    seed) combinations ("bins"), and the number of those combinations with at least one overlapping bin ("pairs",
    max 30 -- the "pairs" column of project1_calibration6.md),
  * MAE: mean over pairs of the calibration-4 per-pair MAE (|link-mean speed SUMO - VISSIM| in mph over overlapping bins).
For a link with < 10 pairs it reports the cause: DEMAND (no route of the SUMO net uses it; compared with the .inpx routing
decisions), EDGE-ID (link absent from the SUMO net / FCD lane ids), TIME (both sims have vehicles on it but at different
times) or NO-VEHICLES-<side>. Then it prints the pair-weighted pooled mean link MAE and the mean over links with >= 20 pairs.
`COUNT MISMATCH link N` is printed if SUMO's vehicle count differs from VISSIM's by more than 25 %.

Repro (SUMO runs take a few minutes; they are cached as JSON in --cache so re-runs are instant):
    python tools/vissim/sparse_links_overlap.py
    python tools/vissim/sparse_links_overlap.py --cache %TEMP%\\opencode\\sparse_links --seeds 10
    python tools/vissim/sparse_links_overlap.py --self-test
Defaults use %TEMP%\\opencode\\cal6w (frozen\\net.xml, frozen\\after.rou.xml, frozen\\sumo.exe), %TEMP%\\opencode\\vissim_ref
(nosig_seed{1,2,3}_traj.csv) and D:\\PROJECT1VISSIM\\Project1.inpx; override with --cal6 / --vissim-ref / --inpx.
"""
import argparse, collections, csv, json, os, re, statistics as st, subprocess, sys, tempfile
import xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

MPH = 2.2369362920544
T0, T1 = 30.1, 330.0
OC = os.path.join(os.environ.get("TEMP", tempfile.gettempdir()), "opencode")


# ---- calibration-4 metric (same definitions as cal4.py profile()/pair()) -------------------------------------------
def profile(rows):
    """rows (t, vehicle id, link, speed mph) -> {link: dict(ts={t: mean speed}, n=vehicles, ns=samples)} in the window."""
    sp = collections.defaultdict(lambda: collections.defaultdict(list))
    vehs = collections.defaultdict(set)
    for t, vid, l, s in rows:
        if T0 - 1e-6 <= t <= T1 + 1e-6:
            sp[l][t].append(s)
            vehs[l].add(vid)
    return {l: dict(ts={t: sum(x) / len(x) for t, x in d.items()}, n=len(vehs[l]), ns=sum(len(x) for x in d.values()))
            for l, d in sp.items()}


def pair(S, V):
    """per link present in both: (overlapping bins, MAE over them); links with no overlapping bin are absent (as cal4)."""
    out = {}
    for l in set(S) & set(V):
        if l == "int":
            continue
        c = [t for t in V[l]["ts"] if t in S[l]["ts"]]
        if c:
            out[l] = (len(c), st.mean(abs(S[l]["ts"][t] - V[l]["ts"][t]) for t in c))
    return out


# ---- inputs ----------------------------------------------------------------------------------------------------------
def read_vissim(ref, seed):
    rows = []
    for r in csv.DictReader(open(os.path.join(ref, f"nosig_seed{seed}_traj.csv"), encoding="utf-8")):
        l = r["link"]
        rows.append((round(float(r["t"]), 1), (r["veh_no"], r["entry_time"]), "int" if int(l) >= 10000 else l,
                     float(r["speed"])))
    return rows


def run_sumo(sumo, net, rou, seed, workdir):
    fp = os.path.join(workdir, f"fcd_s{seed}.xml")
    rp = os.path.join(workdir, f"rou_s{seed}.xml")
    open(rp, "w", encoding="utf-8").write(rou)
    p = subprocess.run([sumo, "-n", net, "-r", rp, "-b", "0", "-e", "330", "--step-length", "0.1", "--seed", str(seed),
                        "--fcd-output", fp, "--no-step-log", "--collision.action", "warn"], capture_output=True, text=True)
    rows = []
    for ts in ET.parse(fp).getroot().iter("timestep"):
        t = round(float(ts.get("time")), 1)
        for v in ts.iter("vehicle"):
            lane = v.get("lane")
            link = lane.rsplit("_", 1)[0]
            link = "int" if not link.isdigit() else link  # internal lanes (:) and connector edges (c*) are excluded
            rows.append((t, v.get("id"), link, float(v.get("speed")) * MPH))
    os.remove(fp)
    return rows


def sumo_profile(seed, a):
    cp = os.path.join(a.cache, f"sumo_s{seed}.json")
    if os.path.exists(cp):
        return {l: dict(d, ts={float(t): s for t, s in d["ts"].items()}) for l, d in json.load(open(cp)).items()}
    rou = open(os.path.join(a.cal6, "frozen", "after.rou.xml"), encoding="utf-8").read().replace('end="60"', 'end="330"')
    assert rou.count('end="330"') == 4
    prof = profile(run_sumo(os.path.join(a.cal6, "frozen", "sumo.exe"), os.path.join(a.cal6, "frozen", "net.xml"),
                            rou, seed, a.cache))
    json.dump(prof, open(cp, "w"))
    return prof


def sumo_route_links(rou_path):
    """numeric edge ids used by any route of the SUMO route file (connector edges c*_* are dropped), with route count."""
    cnt = collections.Counter()
    for m in re.finditer(r'<route\b[^>]*\bedges="([^"]+)"', open(rou_path, encoding="utf-8").read()):
        for e in set(m.group(1).split()):
            if not e.startswith("c"):
                cnt[e] += 1
    return cnt


def vissim_route_links(inpx):
    """links named by the .inpx static routing decisions (decision link, linkSeq < 10000, destLink)."""
    cnt = collections.Counter()
    for dec in ET.parse(inpx).getroot().iter("vehicleRoutingDecisionStatic"):
        for vr in dec.iter("vehicleRouteStatic"):
            ls = {dec.get("link"), vr.get("destLink")}
            ls |= {ref.get("key") for ref in vr.findall("linkSeq/intObjectRef") if int(ref.get("key")) < 10000}
            for l in ls:
                cnt[l] += 1
    return cnt


def net_edges(net_xml):
    return {e.get("id") for e in ET.parse(net_xml).getroot().iter("edge") if e.get("function") != "internal"}


# ---- analysis --------------------------------------------------------------------------------------------------------
def analyse(VP, SP):
    """VP/SP: {seed: profile}. Returns {link: dict(vv, sv, vs, ss, pairs, bins, mae)}."""
    links = sorted({l for p in list(VP.values()) + list(SP.values()) for l in p if l != "int"}, key=int)
    res = {}
    allpairs = {(s, v): pair(SP[s], VP[v]) for s in SP for v in VP}
    for l in links:
        pm = [pr[l] for pr in allpairs.values() if l in pr]
        res[l] = dict(
            vv=st.mean(VP[v].get(l, {}).get("n", 0) for v in VP), sv=st.mean(SP[s].get(l, {}).get("n", 0) for s in SP),
            vs=st.mean(VP[v].get(l, {}).get("ns", 0) for v in VP), ss=st.mean(SP[s].get(l, {}).get("ns", 0) for s in SP),
            pairs=len(pm), bins=sum(n for n, _ in pm), mae=st.mean(m for _, m in pm) if pm else None)
    return res


def pooled(res):
    ok = {l: r for l, r in res.items() if r["pairs"]}
    pooled_all = sum(r["pairs"] * r["mae"] for r in ok.values()) / sum(r["pairs"] for r in ok.values()) if ok else None
    big = [r["mae"] for r in ok.values() if r["pairs"] >= 20]
    return pooled_all, (st.mean(big) if big else None), len(big)


def span(prof_by_seed, l):
    ts = sorted(t for p in prof_by_seed.values() for t in p.get(l, {}).get("ts", {}))
    return (ts[0], st.median(ts), ts[-1]) if ts else None


def cause(l, r, VP, SP, sumo_routes, vis_routes, edges):
    if r["vv"] == 0 and r["sv"] == 0:
        return "NO-VEHICLES-BOTH"
    if edges is not None and l not in edges:
        return "EDGE-ID (link %s not in the SUMO net)" % l
    if l not in sumo_routes and l in vis_routes:
        return "DEMAND (no SUMO route uses it; %d .inpx route(s) do)" % vis_routes[l]
    if l not in sumo_routes:
        return "DEMAND (no route on either side names it)"
    if r["sv"] == 0:
        return "NO-VEHICLES-SUMO (%d SUMO route(s) use it, FCD never shows it)" % sumo_routes[l]
    if r["vv"] == 0:
        return "NO-VEHICLES-VISSIM (SUMO routes: %d)" % sumo_routes[l]
    a, b = span(SP, l), span(VP, l)
    return "TIME (SUMO t %.1f/%.1f/%.1f, VISSIM t %.1f/%.1f/%.1f = first/median/last s)" % (a + b)


def report(res, VP, SP, sumo_routes, vis_routes, edges, out=print):
    out("%4s %8s %8s %9s %9s %6s %7s %7s" % ("link", "VIS veh", "SUMO veh", "VIS smp", "SUMO smp", "pairs", "bins", "MAE"))
    for l, r in res.items():
        out("%4s %8.1f %8.1f %9.0f %9.0f %6d %7d %7s" % (l, r["vv"], r["sv"], r["vs"], r["ss"], r["pairs"], r["bins"],
                                                         "-" if r["mae"] is None else "%.2f" % r["mae"]))
    out("")
    for l, r in res.items():
        if r["pairs"] < 10:
            out("link %s: %d pairs, %d bins -> %s" % (l, r["pairs"], r["bins"], cause(l, r, VP, SP, sumo_routes, vis_routes, edges)))
    for l, r in res.items():
        if abs(r["sv"] - r["vv"]) > 0.25 * r["vv"] or (r["vv"] == 0 and r["sv"] > 0):
            out("COUNT MISMATCH link %s (VISSIM %.1f, SUMO %.1f vehicles)" % (l, r["vv"], r["sv"]))
    pa, big, nbig = pooled(res)
    out("")
    out("pooled mean link MAE, weighted by pair count (links with >=1 pair): %s" % ("n/a" if pa is None else "%.2f mph" % pa))
    out("mean link MAE over links with >= 20 pairs (%d links): %s" % (nbig, "n/a" if big is None else "%.2f mph" % big))


# ---- self test -------------------------------------------------------------------------------------------------------
def self_test():
    # VISSIM: link 1 has vehicle a at t 30.1..30.3 (speeds 10,10,10 mph); link 2 at t 100.0 only.
    V = profile([(30.1, "a", "1", 10.0), (30.2, "a", "1", 10.0), (30.3, "a", "1", 10.0), (100.0, "b", "2", 5.0),
                 (10.0, "z", "1", 99.0)])  # t=10 is outside the window and must be ignored
    # SUMO: link 1 two vehicles at 30.2 (mean 14) and 30.3 (12) and 40.0 (no VISSIM bin); link 2 at 200.0 (different time).
    S = profile([(30.2, "x", "1", 12.0), (30.2, "y", "1", 16.0), (30.3, "x", "1", 12.0), (40.0, "x", "1", 3.0),
                 (200.0, "y", "2", 5.0)])
    assert V["1"]["n"] == 1 and V["1"]["ns"] == 3 and S["1"]["n"] == 2 and S["1"]["ns"] == 4
    p = pair(S, V)
    assert set(p) == {"1"}, p  # link 2: no common bin
    assert p["1"][0] == 2 and abs(p["1"][1] - (4 + 2) / 2) < 1e-12, p
    res = analyse({1: V}, {1: S})
    assert res["1"]["pairs"] == 1 and res["1"]["bins"] == 2 and res["2"]["pairs"] == 0 and res["2"]["mae"] is None
    assert cause("2", res["2"], {1: V}, {1: S}, collections.Counter({"2": 1}), collections.Counter({"2": 1}), {"1", "2"}).startswith("TIME")
    assert cause("2", res["2"], {1: V}, {1: S}, collections.Counter(), collections.Counter({"2": 1}), {"1", "2"}).startswith("DEMAND")
    assert cause("2", res["2"], {1: V}, {1: S}, collections.Counter({"2": 1}), collections.Counter(), {"1"}).startswith("EDGE-ID")
    # pooled: link A 30 pairs MAE 4, link B 5 pairs MAE 10, link C 20 pairs MAE 8
    fake = {"A": dict(pairs=30, mae=4.0), "B": dict(pairs=5, mae=10.0), "C": dict(pairs=20, mae=8.0), "D": dict(pairs=0, mae=None)}
    pa, big, nbig = pooled(fake)
    assert abs(pa - (120 + 50 + 160) / 55) < 1e-12 and big == 6.0 and nbig == 2
    print("self-test OK")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--cal6", default=os.path.join(OC, "cal6w"))
    ap.add_argument("--vissim-ref", default=os.path.join(OC, "vissim_ref"))
    ap.add_argument("--inpx", default=r"D:\PROJECT1VISSIM\Project1.inpx")
    ap.add_argument("--cache", default=os.path.join(OC, "sparse_links"))
    ap.add_argument("--seeds", type=int, default=10)
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    os.makedirs(a.cache, exist_ok=True)
    VP = {s: profile(read_vissim(a.vissim_ref, s)) for s in (1, 2, 3)}
    # determinism: ThreadPoolExecutor.map keeps seed order; each SUMO run is independent and seeded.
    with ThreadPoolExecutor(4) as ex:
        SP = dict(zip(range(1, a.seeds + 1), ex.map(lambda s: sumo_profile(s, a), range(1, a.seeds + 1))))
    fz = os.path.join(a.cal6, "frozen")
    report(analyse(VP, SP), VP, SP, sumo_route_links(os.path.join(fz, "after.rou.xml")), vissim_route_links(a.inpx),
           net_edges(os.path.join(fz, "net.xml")))


if __name__ == "__main__":
    main()
