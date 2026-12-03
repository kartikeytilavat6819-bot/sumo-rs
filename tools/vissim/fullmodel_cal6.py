"""FullModel (vissimW74FullModel=true) vs VISSIM on the true-scale net, calibration-6 protocols.

Reuses the scratch harness in %TEMP%\\opencode\\cal6w (run6.py: read_vissim/profile/pair/run; pois.json + res.json =
cal-6 secure-gap results). Only a scratch copy of the routes is written (cal6w\\runs_fm); the shared net/rou are never edited.
  python fullmodel_cal6.py              # Poisson seeds 1-10 + replay seeds 1-3
  python fullmodel_cal6.py --self-test  # MAE / collision counters on synthetic XML
"""
import json, os, statistics as st, subprocess, sys, tempfile, xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

OC = os.path.join(os.environ.get("TEMP", tempfile.gettempdir()), "opencode")
HERE = os.path.join(OC, "cal6w")
OUT = os.path.join(HERE, "runs_fm")
SUMO = r"C:\Users\karti\sumo-rs-target\debug\sumo.exe"
SG_MAE, SG_COL, SG_EB = 5.49, 0, 45
MPH = 2.2369362920544


def count_warnings(lines):
    """(collisions, emergency brakes) from SUMO stderr lines."""
    return (sum("ollision" in x for x in lines), sum("emergency braking" in x for x in lines))


def fcd_rows(path, mph=MPH):
    """(t, vehicle id, link or 'int', speed mph) from an fcd-output file."""
    rows = []
    for ts in ET.parse(path).getroot().iter("timestep"):
        t = round(float(ts.get("time")), 1)
        for v in ts.iter("vehicle"):
            lane = v.get("lane")
            rows.append((t, v.get("id"), "int" if lane.startswith(":") else lane.rsplit("_", 1)[0], float(v.get("speed")) * mph))
    return rows


def pair_mean(pr):
    return st.mean(x[1] for x in pr.values())


def self_test():
    sys.path.insert(0, HERE)
    import run6 as R
    assert count_warnings(["Warning: Vehicle 'a' collision with vehicle 'b'", "Warning: Vehicle 'a' performs emergency braking",
                           "Warning: Teleporting", ""]) == (1, 1)
    xml = ('<fcd-export><timestep time="31.0"><vehicle id="a" lane="L1_0" speed="10.0"/><vehicle id="b" lane=":n_0_0" speed="3"/></timestep>'
           '<timestep time="32.0"><vehicle id="a" lane="L1_0" speed="20.0"/></timestep></fcd-export>')
    with tempfile.TemporaryDirectory() as d:
        p = os.path.join(d, "f.xml"); open(p, "w").write(xml)
        rows = fcd_rows(p, mph=1.0)
    assert rows == [(31.0, "a", "L1", 10.0), (31.0, "b", "int", 3.0), (32.0, "a", "L1", 20.0)], rows
    links, _ = R.profile(rows)
    # sim mean speed on L1 per t: {31:10, 32:20}; VISSIM: {31:7, 32:24} -> MAE (3+4)/2 = 3.5; 'int' ignored
    vis = {"L1": dict(ts={31.0: 7.0, 32.0: 24.0}), "int": dict(ts={31.0: 0.0})}
    pr = R.pair(links, vis)
    assert pr == {"L1": (2, 3.5)} and pair_mean(pr) == 3.5, pr
    print("self-test ok")


def one_poisson(seed, rou, R, VP):
    rp, fp = os.path.join(OUT, f"fm_prou_s{seed}.xml"), os.path.join(OUT, f"fm_fcd_s{seed}.xml")
    open(rp, "w", encoding="utf-8").write(rou)
    p = subprocess.run([SUMO, "-n", R.NET, "-r", rp, "-b", "0", "-e", "330", "--step-length", "0.1", "--seed", str(seed),
                        "--fcd-output", fp, "--no-step-log", "--collision.action", "warn"], capture_output=True, text=True)
    w = [x for x in p.stderr.splitlines() if x.strip() and "SUMO_HOME" not in x]
    links, _ = R.profile(fcd_rows(fp)); os.remove(fp)
    c, e = count_warnings(w)
    return seed, {v: R.pair(links, VP[v]) for v in VP}, c, e, p.returncode


def main():
    sys.path.insert(0, HERE)
    import run6 as R
    R.SUMO = SUMO
    os.makedirs(OUT, exist_ok=True)
    R.HERE = HERE  # replay writes to cal6w\runs (scratch) as in cal 6
    rou = open(os.path.join(R.FZ, "after.rou.xml"), encoding="utf-8").read().replace('end="60"', 'end="330"')
    assert rou.count('end="330"') == 4
    key = '<param key="vissimW74" value="true"/>'
    assert rou.count(key) == 5
    rou = rou.replace(key, key + '\n        <param key="vissimW74FullModel" value="true"/>')
    assert rou.count("vissimW74FullModel") == 5
    VIS = {s: R.read_vissim(s) for s in (1, 2, 3)}
    VP = {s: R.profile(VIS[s][1])[0] for s in VIS}

    with ThreadPoolExecutor(4) as ex:
        pois = list(ex.map(lambda s: one_poisson(s, rou, R, VP), range(1, 11)))
    bad = [x[0] for x in pois if x[4] != 0]
    if bad: print("WARNING: nonzero sumo return code for Poisson seeds", bad)
    fm_pairs = [(s, v, pr[v]) for s, pr, *_ in pois for v in pr]
    pooled = st.mean(pair_mean(p) for _, _, p in fm_pairs)
    col, eb = sum(x[2] for x in pois), sum(x[3] for x in pois)

    jobs = [("fm", False, s) for s in (1, 2, 3)]
    with ThreadPoolExecutor(3) as ex:
        runs = list(ex.map(lambda a: R.run(*a, VIS[a[2]][0]), jobs))
    rep = {}
    for (m, pin, s), (tag, rows, w, rc, first, nfrom) in zip(jobs, runs):
        links, _ = R.profile(rows)
        rep[s] = R.pair(links, VP[s])
    rep_mae = st.mean(pair_mean(p) for p in rep.values())

    # cal-6 secure-gap references
    old = json.load(open(os.path.join(HERE, "pois.json")))
    old_link, fm_link = {}, {}
    for _, pr, *_ in old:
        for v in pr.values():
            for l, x in v.items(): old_link.setdefault(l, []).append(x[1])
    for _, _, p in fm_pairs:
        for l, x in p.items(): fm_link.setdefault(l, []).append(x[1])
    old_pooled = st.mean(st.mean(x[1] for x in v.values()) for _, pr, *_ in old for v in pr.values())
    res = json.load(open(os.path.join(HERE, "res.json")))
    old_rep = st.mean(pair_mean(res[f"sg_s{s}"]["pairs"][str(s)]) for s in (1, 2, 3))

    print(f"FullModel pooled link MAE {pooled:.2f} mph (secure-gap {SG_MAE}), collisions {col} ({SG_COL}), "
          f"emergency brakes {eb} ({SG_EB}), replay MAE {rep_mae:.2f}")
    print(f"(recomputed cal-6 from pois.json: pooled {old_pooled:.2f}, replay {old_rep:.2f}; replay FullModel per seed "
          + ", ".join(f"s{s} {pair_mean(p):.2f}" for s, p in rep.items()) + ")")
    print("\nlink  secure-gap  FullModel   delta  (mean of per-pair link MAE, Poisson protocol)")
    rows = sorted(((st.mean(fm_link[l]) - st.mean(old_link[l]), l) for l in fm_link if l in old_link),
                  key=lambda x: int(x[1]) if x[1].isdigit() else 0)
    for d, l in rows:
        print(f"{l:>4}  {st.mean(old_link[l]):10.2f}  {st.mean(fm_link[l]):9.2f}  {d:+6.2f}")
    print("\n3 links differing most from cal6:")
    for d, l in sorted(rows, key=lambda x: -abs(x[0]))[:3]:
        print(f"  link {l}: secure-gap {st.mean(old_link[l]):.2f} -> FullModel {st.mean(fm_link[l]):.2f} ({d:+.2f})")


if __name__ == "__main__":
    self_test() if "--self-test" in sys.argv else main()
