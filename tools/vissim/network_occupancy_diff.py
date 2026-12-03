"""Network occupancy N(t) (whole net and per link) and cumulative exits: VISSIM nosig oracle vs SUMO replay, seeds 1-3.
VISSIM: nosig_seed{s}_traj.csv (0.1 s rows, 30.1-330 s). SUMO: the replay_nosig_per_vehicle.md harness (replay_nosig/run.py:
every VISSIM car inserted at its own time/lane/speed, sg model, --seed s, -e 330, step 0.1) with the existing debug\\sumo.exe, --fcd-output.
Buses (VISSIM type 300, SUMO pt_*) are excluded on both sides. N(t) is sampled at integer seconds. Connector (VISSIM link >= 10000)
and SUMO internal lanes (":...") are attributed to the FOLLOWING link the same vehicle occupies next (no following link -> "int").
An "exit" from link L = the vehicle leaves L (next sample is on another link or the vehicle is gone).
  python network_occupancy_diff.py              # run replay, write %TEMP%\\opencode\\network_occupancy.csv, print table + verdict
  python network_occupancy_diff.py --self-test  # synthetic trajectories with known N(t)
"""
import collections, csv, os, subprocess, sys, tempfile, xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

OC = os.path.join(os.environ.get("TEMP", tempfile.gettempdir()), "opencode")
SUMO_EXE = r"C:\Users\karti\sumo-rs-target\debug\sumo.exe"
T0, T1 = 30.1, 330.0
TS = list(range(31, 331))  # 1 s sampling grid
PASS_FRAC = 0.15


def attribute(samples):
    """samples: {vid: [(t10, link, is_internal)]} sorted by t -> {vid: [(t10, link_or_'int')]} with internal -> following link."""
    out = {}
    for vid, seq in samples.items():
        res, nxt = [None] * len(seq), "int"
        for i in range(len(seq) - 1, -1, -1):
            t, l, internal = seq[i]
            if not internal:
                nxt = l; res[i] = (t, l)
            else:
                res[i] = (t, nxt)
        out[vid] = res
    return out


def occupancy(att):
    """({t: N}, {t: {link: n}}, {link: [exit times]}) from attributed samples; N sampled at integer seconds in TS."""
    n, nl, ex = collections.Counter(), collections.defaultdict(collections.Counter), collections.defaultdict(list)
    for vid, seq in att.items():
        for t10, l in seq:
            if t10 % 10 == 0 and t10 // 10 in TS_SET:
                n[t10 // 10] += 1; nl[t10 // 10][l] += 1
        for i, (t10, l) in enumerate(seq):
            last = i == len(seq) - 1
            if last:
                if t10 < round(T1 * 10) - 1:  # vehicle vanished before the end: exit from its last link
                    ex[l].append((t10 + 1) / 10)
            elif seq[i + 1][1] != l:
                ex[l].append(seq[i + 1][0] / 10)
    return n, nl, ex


TS_SET = set(TS)


def read_vissim_rows(lines):
    s = collections.defaultdict(list)
    for r in csv.DictReader(lines):
        if r["veh_type"] == "300": continue
        l = r["link"]
        s[r["veh_no"]].append((round(float(r["t"]) * 10), l, int(l) >= 10000))
    for v in s.values(): v.sort(key=lambda x: x[0])
    return s


def read_fcd(path):
    s = collections.defaultdict(list)
    for ts in ET.parse(path).getroot().iter("timestep"):
        t10 = round(float(ts.get("time")) * 10)
        for v in ts.iter("vehicle"):
            if v.get("id").startswith("pt_"): continue
            lane = v.get("lane")
            internal = lane.startswith(":")
            s[v.get("id")].append((t10, lane if internal else lane.rsplit("_", 1)[0], internal))
    return s  # already in time order


def cum_exits(ex, link, t):
    return sum(1 for x in ex.get(link, []) if x <= t)


def summarize(nv, nlv, nsm, nls):
    """per-seed stats: (mean_v, mean_s, maxdN, t_at_max, mean|dN|, {link: mean|dN_link|})."""
    dn = [nsm.get(t, 0) - nv.get(t, 0) for t in TS]
    mv = sum(nv.get(t, 0) for t in TS) / len(TS); ms = sum(nsm.get(t, 0) for t in TS) / len(TS)
    k = max(range(len(TS)), key=lambda i: abs(dn[i]))
    links = set(l for t in nlv for l in nlv[t]) | set(l for t in nls for l in nls[t])
    ml = {l: sum(abs(nls.get(t, {}).get(l, 0) - nlv.get(t, {}).get(l, 0)) for t in TS) / len(TS) for l in links}
    return mv, ms, abs(dn[k]), TS[k], sum(abs(x) for x in dn) / len(TS), ml


def self_test():
    # vehicle a: link 1 for t 31..40 (samples 0.1 s), connector 10005 t 40.1..41, link 2 t 41.1..60 (last sample 60 -> exits at 60.1)
    # vehicle b: link 1 from 35..335 -> still present at the end, no exit
    def rows(vid, a10, b10, link):
        return [(t, link, int(link) >= 10000) for t in range(a10, b10 + 1)]
    sv = {"a": rows("a", 310, 400, "1") + rows("a", 401, 410, "10005") + rows("a", 411, 600, "2"),
          "b": rows("b", 350, 3300, "1")}
    att = attribute(sv)
    assert [l for _, l in att["a"][91:101]] == ["2"] * 10  # connector -> following link
    n, nl, ex = occupancy(att)
    assert n[31] == 1 and n[34] == 1 and n[35] == 2 and n[60] == 2 and n[61] == 1 and n[330] == 1, dict(n)
    assert nl[41]["2"] == 1 and nl[41]["1"] == 1 and nl[50]["2"] == 1 and nl[50]["1"] == 1
    assert len(ex["1"]) == 1 and abs(ex["1"][0] - 40.1) < 1e-9, ex["1"]  # a leaves link 1 (into connector -> link 2) at 40.1
    assert abs(ex["2"][0] - 60.1) < 1e-9 and len(ex["2"]) == 1 and cum_exits(ex, "2", 60.0) == 0 and cum_exits(ex, "2", 61.0) == 1
    # SUMO side: b runs 1 s ahead (leaves one second earlier) -> dN known
    sm = {"a": sv["a"], "b": rows("b", 350, 2800, "1")}
    n2, nl2, _ = occupancy(attribute(sm))
    mv, ms, mx, tm, md, ml = summarize(n, nl, n2, nl2)
    assert mx == 1 and tm == 281 and abs(md - 50 / 300) < 1e-12 and abs(ml["1"] - 50 / 300) < 1e-12, (mx, tm, md, ml)
    assert abs(mv - ms - 50 / 300) < 1e-12
    print("self-test ok")


def run_sumo(seed, veh, d):
    sys.path.insert(0, os.path.join(OC, "replay_nosig"))
    import run as R  # module level only defines functions/constants
    xml, _ = R.routes_xml(veh, "sg", False)
    rp, fp = os.path.join(d, f"rou_s{seed}.xml"), os.path.join(d, f"fcd_s{seed}.xml")
    open(rp, "w", encoding="utf-8").write(xml)
    subprocess.run([SUMO_EXE, "-n", R.NET, "-r", rp, "-b", "0", "-e", "330", "--step-length", "0.1", "--seed", str(seed),
                    "--fcd-output", fp, "--no-step-log", "--collision.action", "warn"], capture_output=True, text=True)
    s = read_fcd(fp)
    os.remove(fp)
    return s


def main():
    sys.path.insert(0, os.path.join(OC, "replay_nosig"))
    import run as R
    d = os.path.join(OC, "network_occupancy"); os.makedirs(d, exist_ok=True)
    vis, veh = {}, {}
    for s in (1, 2, 3):
        with open(os.path.join(OC, "vissim_ref", f"nosig_seed{s}_traj.csv"), encoding="utf-8") as f:
            vis[s] = attribute(read_vissim_rows(f))
        veh[s] = R.read_vissim(s)[0]
    with ThreadPoolExecutor(3) as ex:
        sm = dict(zip((1, 2, 3), ex.map(lambda s: attribute(run_sumo(s, veh[s], d)), (1, 2, 3))))
    out = os.path.join(OC, "network_occupancy.csv")
    sum_dn, sum_n, bad = [], [], collections.defaultdict(list)
    with open(out, "w", newline="") as f:
        w = csv.writer(f); w.writerow(["t", "seed", "N_vissim", "N_sumo"])
        for s in (1, 2, 3):
            nv, nlv, exv = occupancy(vis[s]); ns, nls, exs = occupancy(sm[s])
            for t in TS: w.writerow([t, s, nv.get(t, 0), ns.get(t, 0)])
            mv, ms, mx, tm, md, ml = summarize(nv, nlv, ns, nls)
            ev = sum(len(x) for l, x in exv.items() if l != "int"); es = sum(len(x) for l, x in exs.items() if l != "int")
            print(f"seed {s}: mean N vissim={mv:.2f} sumo={ms:.2f}, max|dN|={mx} at t={tm}, exits vissim={ev} sumo={es}")
            for l, v in sorted(ml.items(), key=lambda kv: -kv[1])[:5]:
                print(f"    link {l:>5}: mean|dN_link|={v:.2f}  (mean N vissim={sum(nlv.get(t, {}).get(l, 0) for t in TS) / len(TS):.2f} "
                      f"sumo={sum(nls.get(t, {}).get(l, 0) for t in TS) / len(TS):.2f}; cum exits at 330 s vissim={cum_exits(exv, l, T1)} "
                      f"sumo={cum_exits(exs, l, T1)})")
            for l, v in ml.items(): bad[l].append(v)
            sum_dn.append(md); sum_n.append(mv)
    worse = sorted((l for l, v in bad.items() if l != "int" and sum(v) / 3 > 2.0), key=lambda l: int(l))
    mdn, mn = sum(sum_dn) / 3, sum(sum_n) / 3
    frac = mdn / mn if mn else float("inf")
    print(f"occupancy: mean dN={mdn:.2f} ({100 * frac:.1f} %), links worse than 2 vehicles: {', '.join(worse) if worse else 'none'}")
    print("PASS" if frac < PASS_FRAC else f"FAIL (>= {100 * PASS_FRAC:.0f} %): links {', '.join(worse) if worse else 'none above 2 vehicles'}")
    print(f"wrote {out}")


if __name__ == "__main__":
    self_test() if "--self-test" in sys.argv else main()
