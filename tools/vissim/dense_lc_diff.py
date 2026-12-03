#!/usr/bin/env python3
"""Does the vissimW74LaneChange hook change lane changing on the multi-lane dense scenario?

Builds the dense scenario (build_dense_scenario.py), then runs the already-built sumo binary for
hook off/on x w74ax 1.0/4.0 x seeds 1-3 (12 runs) with --lanechange-output. Prints and writes a
table (total lane changes, left/right split, arrivals, collisions) and a byte-compare of off vs on
lc.xml (after the generated-on header). PASS only if, for at least one w74ax, on-vs-off totals
differ in all 3 seeds.  --self-test parses a tiny synthetic lc.xml.
"""
import argparse
import concurrent.futures as cf
import os
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
SUMO = r"C:\Users\karti\sumo-rs-target\debug\sumo.exe"
NETCONVERT = r"C:\Users\karti\sumo-rs-target\debug\netconvert.exe"
AXES, SEEDS = ("1.0", "4.0"), (1, 2, 3)


def parse_lc(path):
    """-> (total, left, right); dir > 0 is a change to the left."""
    ch = list(ET.parse(path).getroot().iter("change"))
    left = sum(1 for c in ch if int(c.get("dir", "0")) > 0)
    right = sum(1 for c in ch if int(c.get("dir", "0")) < 0)
    return len(ch), left, right


def body(path):
    return open(path, encoding="utf-8").read().split("-->", 1)[-1]


def self_test():
    xml = ('<lanechange-export><change id="a" dir="1"/><change id="b" dir="-1"/>'
           '<change id="c" dir="-1"/></lanechange-export>')
    with tempfile.TemporaryDirectory() as d:
        p = os.path.join(d, "lc.xml")
        open(p, "w").write(xml)
        assert parse_lc(p) == (3, 1, 2), parse_lc(p)
    print("self-test OK")


def run(d, seed):
    p = subprocess.run([SUMO, "-n", "dense.net.xml", "-r", "dense.rou.xml", "-b", "0", "-e", "900",
                        "--step-length", "0.1", "--seed", str(seed), "--tripinfo-output", "ti.xml",
                        "--lanechange-output", "lc.xml", "--statistic-output", "stat.xml",
                        "--collision.action", "warn", "--no-step-log"],
                       cwd=d, capture_output=True, text=True)
    if p.returncode:
        sys.exit("sumo failed in %s:\n%s" % (d, (p.stdout + p.stderr)[-800:]))
    st = ET.parse(os.path.join(d, "stat.xml")).getroot()
    arrived = len(list(ET.parse(os.path.join(d, "ti.xml")).getroot().iter("tripinfo")))
    return parse_lc(os.path.join(d, "lc.xml")) + (arrived, int(st.find("safety").get("collisions")))


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--out", default=os.path.join(tempfile.gettempdir(), "opencode", "dense_lc_diff"))
    ap.add_argument("--jobs", type=int, default=4)
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    if not os.path.exists(SUMO):
        sys.exit("missing %s (build it; this script does not rebuild)" % SUMO)
    net = os.path.join(a.out, "net")
    subprocess.run([sys.executable, os.path.join(HERE, "build_dense_scenario.py"), "--out", net,
                    "--netconvert", NETCONVERT], check=True, stdout=subprocess.DEVNULL)
    rou = open(os.path.join(net, "dense.rou.xml")).read()
    net_xml = open(os.path.join(net, "dense.net.xml")).read()

    jobs = []
    for ax in AXES:
        for hook in ("false", "true"):
            for seed in SEEDS:
                d = os.path.join(a.out, "ax%s_%s_s%d" % (ax, hook, seed))
                os.makedirs(d, exist_ok=True)
                r = rou.replace('<param key="w74ax" value="2.0"/>', '<param key="w74ax" value="%s"/>' % ax)
                r = r.replace('<param key="vissimW74" value="true"/>',
                              '<param key="vissimW74" value="true"/>\n        '
                              '<param key="vissimW74LaneChange" value="%s"/>' % hook)
                open(os.path.join(d, "dense.rou.xml"), "w").write(r)
                open(os.path.join(d, "dense.net.xml"), "w").write(net_xml)
                jobs.append((ax, hook, seed, d))
    with cf.ThreadPoolExecutor(a.jobs) as ex:
        res = dict(zip([j[:3] for j in jobs], ex.map(lambda j: run(j[3], j[2]), jobs)))

    lines = ["| w74ax | hook | seed | lane changes | left | right | arrived | collisions | lc.xml off==on |",
             "|---|---|---|---|---|---|---|---|---|"]
    differs = {ax: 0 for ax in AXES}
    for ax in AXES:
        for hook in ("false", "true"):
            for seed in SEEDS:
                t, l, r, arr, col = res[(ax, hook, seed)]
                same = ""
                if hook == "true":
                    off = os.path.join(a.out, "ax%s_false_s%d" % (ax, seed), "lc.xml")
                    on = os.path.join(a.out, "ax%s_true_s%d" % (ax, seed), "lc.xml")
                    same = str(body(off) == body(on))
                    differs[ax] += res[(ax, "false", seed)][0] != t
                lines.append("| %s | %s | %d | %d | %d | %d | %d | %d | %s |"
                             % (ax, "on" if hook == "true" else "off", seed, t, l, r, arr, col, same))
    ok = any(n == len(SEEDS) for n in differs.values())
    lines.append("")
    lines.append("seeds with differing on-vs-off totals: %s" % differs)
    lines.append("PASS" if ok else "FAIL: hook still has no effect on lane-change totals; the remaining "
                 "stubs are the real reserve (FUN_180387760), GapParams, front/rear-reach checks and "
                 "cooperative informing in MSCFModel_Wiedemann / MSLCM_LC2013::wants_change")
    text = "\n".join(lines)
    print(text)
    open(os.path.join(a.out, "dense_lc_diff.md"), "w", encoding="utf-8").write(text + "\n")
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
