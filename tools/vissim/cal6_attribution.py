"""Attribute the cal5 -> cal6 pooled link-MAE drop (6.89 -> 5.49 mph) to single changes.

Each variant reverts exactly ONE cal6 change on top of the current build_scenario.py output and re-runs the cal6 Poisson
protocol (seeds 1-10 x VISSIM nosig seeds 1-3, window 30.1-330 s). Reuses the cal6 harness in %TEMP%\\opencode\\cal6w
(run6.py profile/pair/read_vissim, frozen sumo.exe + net). Writes only to %TEMP%\\opencode\\cal6_attr.
Usage: python cal6_attribution.py [--self-test] [--only NAME ...]
"""
import os, re, subprocess, sys, statistics as st, xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

OC = os.path.join(os.environ.get("TEMP", ""), "opencode")
W = os.path.join(OC, "cal6w")
OUT = os.path.join(OC, "cal6_attr")
HERE = os.path.dirname(os.path.abspath(__file__))
CAL6 = 5.49
SEEDS = range(1, 11)


def pooled_mae(pairs):
    """pairs: list of {link: (n_samples, mae)}; pooled MAE = mean over pairs of the mean link MAE (cal6 headline)."""
    return st.mean(st.mean(x[1] for x in p.values()) for p in pairs if p)


def self_test():
    assert pooled_mae([{"1": (5, 2.0), "2": (5, 4.0)}, {"1": (9, 6.0)}]) == 4.5  # (3.0 + 6.0) / 2
    assert pooled_mae([{"1": (1, 1.0)}, {}]) == 1.0  # empty pair ignored
    print("self-test ok")


# --- variants: text edits of a builder rou (end already 330) ---------------------------------------------------------
def regular(rou):  # exp(r) -> period 1/r
    return re.sub(r'period="exp\(([\d.]+)\)"', lambda m: 'period="%.6f"' % (1 / float(m.group(1))), rou)


def single_vtype(rou):
    assert 'type="vcomp_1"' in rou
    return rou.replace('type="vcomp_1"', 'type="vissim_100_50"')


def no_bus(rou):
    rou = re.sub(r' decel="0\.85"', "", rou)
    return re.sub(r'\s*<stop [^>]*/>', "", rou)


def build(name, patches):
    """Run the current builder into OUT/<name> (patches: dict of module attr -> replacement). Returns (net, rou text)."""
    sys.path.insert(0, HERE)
    import build_scenario as b
    d = os.path.join(OUT, name)
    os.makedirs(d, exist_ok=True)
    b.OUTDIR, b.NET = d, os.path.join(d, "Project1.net.xml")
    old = {k: getattr(b, k) for k in patches}
    for k, v in patches.items():
        setattr(b, k, v)
    argv, sys.argv = sys.argv, ["x", "--netconvert", os.path.join(W, "netconvert.exe")]
    try:
        b.main()
    finally:
        sys.argv = argv
        for k, v in old.items():
            setattr(b, k, v)
    return b.NET, open(os.path.join(d, "Project1.rou.xml"), encoding="utf-8").read().replace('end="60"', 'end="330"')


def main():
    if "--self-test" in sys.argv:
        return self_test()
    only = sys.argv[sys.argv.index("--only") + 1:] if "--only" in sys.argv else None
    sys.path.insert(0, W)
    import run6 as R  # cal6 harness: profile / pair / read_vissim, frozen sumo.exe + cal6 net
    os.makedirs(OUT, exist_ok=True)
    VP = {s: R.profile(R.read_vissim(s)[1])[0] for s in (1, 2, 3)}
    base_rou = open(os.path.join(R.FZ, "after.rou.xml"), encoding="utf-8").read().replace('end="60"', 'end="330"')

    def run(tag, net, rou):
        def one(seed):
            rp, fp = os.path.join(OUT, "%s_s%d.rou.xml" % (tag, seed)), os.path.join(OUT, "%s_s%d.fcd.xml" % (tag, seed))
            open(rp, "w", encoding="utf-8").write(rou)
            subprocess.run([R.SUMO, "-n", net, "-r", rp, "-b", "0", "-e", "330", "--step-length", "0.1", "--seed", str(seed),
                            "--fcd-output", fp, "--no-step-log", "--collision.action", "warn"], capture_output=True, text=True)
            rows = []
            for ts in ET.parse(fp).getroot().iter("timestep"):
                t = round(float(ts.get("time")), 1)
                for v in ts.iter("vehicle"):
                    lane = v.get("lane")
                    rows.append((t, v.get("id"), "int" if lane.startswith(":") else lane.rsplit("_", 1)[0],
                                 float(v.get("speed")) * R.MPH))
            os.remove(fp)
            links, _ = R.profile(rows)
            return [R.pair(links, VP[v]) for v in VP]
        with ThreadPoolExecutor(4) as ex:
            ps = [p for r in ex.map(one, SEEDS) for p in r]
        perl = {l: st.mean(p[l][1] for p in ps if l in p) for l in sorted({l for p in ps for l in p}, key=str)}
        return pooled_mae(ps), perl

    LK = ("7", "13", "17", "18")
    fmt = lambda pl: " ".join("L%s=%.2f" % (l, pl.get(l, float("nan"))) for l in LK)
    base, bpl = run("base", R.NET, base_rou)
    print("base: %.2f +- 0.2 (cal6 %.2f) %s" % (base, CAL6, fmt(bpl)), flush=True)
    if not 5.2 <= base <= 5.8:
        print("base outside 5.2-5.8: harness not reproduced, aborting")
        sys.exit(1)
    no_caps = lambda net_text, root, lane_kmh: (net_text, {})
    variants = {
        "regular-arrivals": lambda: (R.NET, regular(base_rou)),
        "single-vtype": lambda: (R.NET, single_vtype(base_rou)),
        "no-curve-caps": lambda: build("nocaps", {"apply_curve_caps": no_caps}),
        # no split passive nodes -> no c<a>_<b> edges, so with_connectors adds none
        "no-connector-edges": lambda: build("noconn", {"passive_nodes": lambda root, net_root: []}),
        "no-bus-decel-stops": lambda: (R.NET, no_bus(base_rou)),
    }
    for name, mk in variants.items():
        if only and name not in only:
            continue
        net, rou = mk()
        m, pl = run(name, net, rou)
        print("variant %s: pooled link MAE %.2f mph (delta vs cal6 5.49: %+.2f, vs base run %+.2f) %s" % (name, m, m - CAL6, m - base, fmt(pl)), flush=True)


if __name__ == "__main__":
    main()
