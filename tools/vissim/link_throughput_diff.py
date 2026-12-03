"""Per-link vehicle throughput and node turn fractions: VISSIM nosig (seeds 1-3) vs cal6 SUMO replay (seeds 1-10).

Problem (sparse_links_overlap.md, STATUS.md s.3 "Arrival process"): vehicles per seed per link differ in both directions
(link 5 SUMO 39.6 vs VISSIM 33.3, links 8-10 29 vs 34-36, link 3 1.5 vs 4.0). Routing/turn-ratio mismatch or blocking?

Counts distinct non-bus vehicles with a sample on each link in 30.1-330 s (VISSIM: veh_type != 300, id (veh_no, entry_time);
SUMO: ids flow_*; buses are pt_*). Prints per link VISSIM mean+-sd, SUMO mean+-sd and
z = (SUMO mean - VISSIM mean) / sqrt(sd_v^2/3 + sd_s^2/10), sd floored at 1.0; |z| > 3 is flagged. Then per node with more
than one outgoing link (nodes = SUMO junctions, merged across connector edges c<a>_<b>): turn fraction = count out of
link / sum of counts of the links into the node, per side; a difference > 0.1 is flagged.

    python tools/vissim/link_throughput_diff.py [--cache DIR] [--seeds 10]
    python tools/vissim/link_throughput_diff.py --self-test
Reuses the SUMO runs of sparse_links_overlap.py (needs %TEMP%\\opencode\\cal6w\\frozen, vissim_ref); vehicle sets cached as JSON.

Full run output, last line:
    THROUGHPUT links_flagged=1 nodes_flagged=0 worst_link=10 worst_z=-3.05
"""
import argparse, csv, json, math, os, statistics as st, sys
import xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import sparse_links_overlap as sl

T0, T1 = sl.T0, sl.T1
OC = sl.OC


def vissim_counts(path):
    """{link: n distinct non-bus vehicles} with a sample on a real link (< 10000) in the window."""
    v = {}
    for r in csv.DictReader(open(path, encoding="utf-8")):
        t, l = float(r["t"]), r["link"]
        if r["veh_type"] == "300" or int(l) >= 10000 or not T0 - 1e-6 <= t <= T1 + 1e-6:
            continue
        v.setdefault(l, set()).add((r["veh_no"], r["entry_time"]))
    return {l: len(s) for l, s in v.items()}


def sumo_counts(rows):
    """rows (t, id, link, speed) -> {link: n distinct flow_* vehicles} in the window."""
    v = {}
    for t, vid, l, _ in rows:
        if l != "int" and vid.startswith("flow_") and T0 - 1e-6 <= t <= T1 + 1e-6:
            v.setdefault(l, set()).add(vid)
    return {l: len(s) for l, s in v.items()}


def nodes_from_net(net_xml):
    """[(in links, out links)] of logical nodes: SUMO node ids merged over connector edges (c*), numeric edges only."""
    edges = [e for e in ET.parse(net_xml).getroot().iter("edge") if e.get("function") != "internal"]
    par = {}

    def f(x):
        while par.setdefault(x, x) != x:
            par[x] = par[par[x]]
            x = par[x]
        return x
    for e in edges:
        f(e.get("from")), f(e.get("to"))
        if not e.get("id").isdigit():
            par[f(e.get("from"))] = f(e.get("to"))
    grp = {}
    for e in edges:
        if e.get("id").isdigit():
            grp.setdefault(f(e.get("to")), ([], []))[0].append(e.get("id"))
            grp.setdefault(f(e.get("from")), ([], []))[1].append(e.get("id"))
    return [(sorted(i, key=int), sorted(o, key=int)) for i, o in grp.values() if len(o) > 1]


def stats(per_seed, link):
    x = [c.get(link, 0) for c in per_seed]
    return st.mean(x), (st.stdev(x) if len(x) > 1 else 0.0)


def zscore(mv, sdv, nv, ms, sds, ns):
    return (ms - mv) / math.sqrt(max(sdv, 1.0) ** 2 / nv + max(sds, 1.0) ** 2 / ns)


def analyse(V, S, nodes, out=print):
    links = sorted({l for c in V + S for l in c}, key=int)
    out("%4s %14s %14s %7s" % ("link", "VISSIM m+-sd", "SUMO m+-sd", "z"))
    nflag, worst = 0, (None, 0.0)
    for l in links:
        mv, sv = stats(V, l)
        ms, ss = stats(S, l)
        z = zscore(mv, sv, len(V), ms, ss, len(S))
        fl = abs(z) > 3
        nflag += fl
        if abs(z) > abs(worst[1]):
            worst = (l, z)
        out("%4s %6.1f+-%5.1f %6.1f+-%5.1f %7.2f %s" % (l, mv, sv, ms, ss, z, "FLAG" if fl else ""))
    out("")
    mflag = 0
    for ins, outs in nodes:
        tot = [sum(stats(side, i)[0] for i in ins) for side in (V, S)]
        out("node in %s out %s (into node: VISSIM %.1f, SUMO %.1f)" % (ins, outs, tot[0], tot[1]))
        for o in outs:
            fv, fs = [(stats(side, o)[0] / t if t else 0.0) for side, t in zip((V, S), tot)]
            fl = abs(fv - fs) > 0.1
            mflag += fl
            out("  out %4s  VISSIM %.3f  SUMO %.3f  diff %+.3f %s" % (o, fv, fs, fs - fv, "FLAG" if fl else ""))
    line = "THROUGHPUT links_flagged=%d nodes_flagged=%d worst_link=%s worst_z=%.2f" % (nflag, mflag, worst[0], worst[1])
    out(line)
    return line


def self_test():
    p = os.path.join(os.environ.get("TEMP", "."), "ltd_selftest.csv")
    open(p, "w", encoding="utf-8").write(
        "t,veh_no,entry_time,veh_type,link\n30.1,1,5,100,5\n30.2,1,5,100,5\n30.1,2,5,100,5\n30.1,3,5,300,5\n"
        "10.0,4,1,100,5\n30.1,5,5,100,10007\n40.0,1,5,100,6\n")
    assert vissim_counts(p) == {"5": 2, "6": 1}
    os.remove(p)
    assert sumo_counts([(31, "flow_5.0", "5", 1), (31, "flow_5.0", "5", 1), (31, "pt_1_0", "5", 1), (5, "flow_5.1", "5", 1),
                        (40, "flow_5.2", "int", 1)]) == {"5": 1}
    # z: means 10 vs 16, sds floored to 1: 6 / sqrt(1/3 + 1/10)
    assert abs(zscore(10, 0.2, 3, 16, 3.0, 10) - 6 / math.sqrt(1 / 3 + 9 / 10)) < 1e-12
    n = os.path.join(os.environ.get("TEMP", "."), "ltd_selftest.net.xml")
    open(n, "w").write('<net><edge id="1" from="a" to="b"/><edge id="2" from="b" to="c"/><edge id="3" from="b" to="d"/>'
                       '<edge id="c2_9" from="c" to="e"/><edge id="9" from="e" to="f"/><edge id=":x_0" function="internal"/></net>')
    nodes = nodes_from_net(n)
    os.remove(n)
    assert nodes == [(["1"], ["2", "3"])], nodes
    V = [{"1": 10, "2": 6, "3": 4}] * 3
    S = [{"1": 10, "2": 2, "3": 8}, {"1": 10, "2": 2, "3": 8}]
    lines = []
    last = analyse(V, S, nodes, out=lines.append)
    assert "nodes_flagged=2" in last and "links_flagged=" in last, last
    print("self-test ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--cal6", default=os.path.join(OC, "cal6w"))
    ap.add_argument("--vissim-ref", default=os.path.join(OC, "vissim_ref"))
    ap.add_argument("--cache", default=os.path.join(OC, "link_throughput"))
    ap.add_argument("--seeds", type=int, default=10)
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    os.makedirs(a.cache, exist_ok=True)
    fz = os.path.join(a.cal6, "frozen")
    V = [vissim_counts(os.path.join(a.vissim_ref, f"nosig_seed{s}_traj.csv")) for s in (1, 2, 3)]

    def one(s):
        cp = os.path.join(a.cache, f"sumo_counts_s{s}.json")
        if os.path.exists(cp):
            return json.load(open(cp))
        rou = open(os.path.join(fz, "after.rou.xml"), encoding="utf-8").read().replace('end="60"', 'end="330"')
        c = sumo_counts(sl.run_sumo(os.path.join(fz, "sumo.exe"), os.path.join(fz, "net.xml"), rou, s, a.cache))
        json.dump(c, open(cp, "w"))
        return c
    # determinism: map keeps seed order; each SUMO run is independent and seeded.
    with ThreadPoolExecutor(4) as ex:
        S = list(ex.map(one, range(1, a.seeds + 1)))
    analyse(V, S, nodes_from_net(os.path.join(fz, "net.xml")))


if __name__ == "__main__":
    main()
