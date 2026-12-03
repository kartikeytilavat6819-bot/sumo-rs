"""Fit vType accel / decel so the SUMO replay accelerates and brakes like VISSIM (nosig seeds 1-3, t 30.1-330 s, no buses).

Leader-free phase only (accel_profile_oracle.accel_samples), mean-speed bins 0-5, 5-10, 10-15, 15-20 m/s.
Statistics per bin: accel group = p50/p95 of a>0, decel group = p5/p50 of a<0. A bin is "ok" in a group when BOTH of
its statistics are within 25 % of VISSIM (ratio S/V in 0.75-1.25); bins_ok counts both groups (max 8).
Grid: accel {1.0,1.5,2.0,2.6} x decel {1.5,2.5,3.5,4.5}, applied to the three car vTypes (vissim_100/190/200_50) of the
cal6 replay (cal6w/frozen net + sumo.exe, VISSIM departures replayed per vehicle). emergencyDecel stays at the SUMO
default unless --emergency-decel is given. For the best pair (most bins_ok, ties -> first in grid order)
the cal6 Poisson link-MAE protocol (after.rou.xml, seeds 1-10 x VISSIM seeds 1-3) is run and
compared with the cal6 baseline 5.49 mph.

Repro (repo root, ~1 h: 16 pairs x 3 replays + 10 Poisson runs):
  python tools/vissim/accel_decel_fit.py
  python tools/vissim/accel_decel_fit.py --self-test
Options: --pairs 2.0:3.5,2.6:4.5 (subset), --no-mae, --jobs 4, --emergency-decel 9.
"""
import argparse, collections, math, os, re, statistics as st, subprocess, sys, xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import accel_profile_oracle as O
import free_speed_ks as F

OC = os.environ.get("OC_DIR", r"C:\Users\karti\AppData\Local\Temp\opencode")
CAL6W = os.path.join(OC, "cal6w")
ACCELS, DECELS = (1.0, 1.5, 2.0, 2.6), (1.5, 2.5, 3.5, 4.5)
NB = 4  # bins 0-5 .. 15-20 (nothing above 20 m/s in either source)
CAL6 = 5.49
TOL = 0.25


def patch_vtypes(xml, accel, decel, emerg=None):
    """set accel/decel (and emergencyDecel) on the car vTypes vissim_<n>_50; buses and everything else untouched."""
    def one(m):
        tag = re.sub(r'\s(accel|decel|emergencyDecel)="[^"]*"', "", m.group(0))
        extra = f' accel="{accel}" decel="{decel}"' + (f' emergencyDecel="{emerg}"' if emerg is not None else "")
        return tag.replace(f'id="{m.group(1)}"', f'id="{m.group(1)}"{extra}', 1)
    out, n = re.subn(r'<vType id="(vissim_\d+_50)"[^>]*>', one, xml)
    assert n == 3, n
    return out


def free_bins(samples):
    """[(bin, phase, a)] -> {bin: (a p50, a p95, d p5, d p50)} for the leader-free phase, bins 0..NB-1."""
    return {b: O.stats([a for bb, ph, a in samples if bb == b and ph == "free"]) for b in range(NB)}


def ratio_ok(s, v):
    return not (math.isnan(s) or math.isnan(v)) and v != 0 and abs(s / v - 1) <= TOL


def bins_ok(V, S):
    """(accel-group bins ok, decel-group bins ok), each out of NB; both statistics of a bin must be within 25 %."""
    a = sum(ratio_ok(S[b][0], V[b][0]) and ratio_ok(S[b][1], V[b][1]) for b in range(NB))
    d = sum(ratio_ok(S[b][2], V[b][2]) and ratio_ok(S[b][3], V[b][3]) for b in range(NB))
    return a, d


def fmt_stats(S):
    return " | ".join(f"{S[b][0]:.2f}/{S[b][1]:.2f} {S[b][2]:.2f}/{S[b][3]:.2f}" for b in range(NB))


def rows_from_fcd(fp):
    rows = []
    for _e, el in ET.iterparse(fp, events=("end",)):
        if el.tag != "timestep":
            continue
        t = round(float(el.get("time")), 1)
        for v in el.iter("vehicle"):
            lane = v.get("lane")
            link, ln = (None, None) if lane.startswith(":") else lane.rsplit("_", 1)
            vt = v.get("type", "")
            vt = vt.split("_")[1] if vt.startswith("vissim_") and not v.get("id").startswith("pt_") else "300"
            rows.append((t, v.get("id"), link, ln, float(v.get("pos")), float(v.get("speed")) * F.MPH, vt))
        el.clear()
    return rows


def sumo(R, net, rou_text, tag, seed, workdir):
    rp, fp = os.path.join(workdir, f"rou_{tag}.xml"), os.path.join(workdir, f"fcd_{tag}.xml")
    open(rp, "w", encoding="utf-8").write(rou_text)
    p = subprocess.run([R.SUMO, "-n", net, "-r", rp, "-b", "0", "-e", "330", "--step-length", "0.1", "--seed", str(seed),
                        "--fcd-output", fp, "--no-step-log", "--collision.action", "warn"], capture_output=True, text=True)
    if p.returncode != 0:
        sys.exit(f"sumo failed for {tag}: {p.stderr[-500:]}")
    return fp


def replay_samples(R, veh, seed, accel, decel, emerg, workdir):
    xml, _ = R.routes_xml(veh, "sg", False)
    fp = sumo(R, R.NET, patch_vtypes(xml, accel, decel, emerg), f"a{accel}_d{decel}_s{seed}", seed, workdir)
    smp = O.accel_samples(rows_from_fcd(fp))
    os.remove(fp)
    return smp


def poisson_mae(R, accel, decel, emerg, workdir, jobs):
    """cal6 headline: mean over (seed 1-10, VISSIM seed 1-3) of the mean link MAE, window 30.1-330 s."""
    rou = patch_vtypes(open(os.path.join(R.FZ, "after.rou.xml"), encoding="utf-8").read().replace('end="60"', 'end="330"'),
                       accel, decel, emerg)
    VP = {s: R.profile(R.read_vissim(s)[1])[0] for s in (1, 2, 3)}

    def one(seed):
        fp = sumo(R, R.NET, rou, f"pois_a{accel}_d{decel}_s{seed}", seed, workdir)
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
    with ThreadPoolExecutor(jobs) as ex:
        ps = [p for r in ex.map(one, range(1, 11)) for p in r]
    return st.mean(st.mean(x[1] for x in p.values()) for p in ps if p)


def self_test():
    # synthetic constant a = 1.5 m/s^2 trace: free phase, speeds 0..~20 m/s, all four bins get exactly 1.5
    rows, v, pos = [], 0.0, 0.0
    for k in range(140):
        rows.append((round(30.1 + k * 0.1, 1), "1", "5", "5-1", pos, v * F.MPH, "100"))
        v += 1.5 * O.DT
        pos += v * O.DT
    V = free_bins(O.accel_samples(rows))
    assert all(abs(V[b][0] - 1.5) < 1e-9 and abs(V[b][1] - 1.5) < 1e-9 for b in range(NB)), V
    assert all(math.isnan(V[b][2]) for b in range(NB))  # no braking samples
    S = {b: (1.5 * 1.2, 1.5 * 0.8, -2.0, -1.0) for b in range(NB)}  # accel +20 % / -20 % (ok), decel NaN-vs-value (not ok)
    assert bins_ok(V, S) == (4, 0), bins_ok(V, S)
    S[2] = (1.5 * 1.3, 1.5, -2.0, -1.0)
    assert bins_ok(V, S)[0] == 3
    D = {b: (1.0, 2.0, -2.5, -1.0) for b in range(NB)}
    assert bins_ok(D, {b: (1.0, 2.0, -2.5 * 1.2, -1.0 * 0.8) for b in range(NB)}) == (4, 4)
    assert bins_ok(D, {b: (1.0, 2.0, -4.5, -1.0) for b in range(NB)}) == (4, 0)
    x = patch_vtypes('<vType id="vissim_100_50" length="4" accel="2.136" carFollowModel="W">\n</vType>'
                     '<vType id="vissim_190_50" decel="9">\n</vType><vType id="vissim_200_50" accel="1">\n</vType>'
                     '<vType id="vissimBus_1" accel="3">\n</vType>', 2.0, 3.5)
    assert x.count('accel="2.0" decel="3.5"') == 3 and 'accel="3"' in x and "2.136" not in x and 'decel="9"' not in x, x
    print("self-test PASS")
    return 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--pairs", default="", help="accel:decel,... instead of the full grid")
    ap.add_argument("--no-mae", action="store_true")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--emergency-decel", type=float, default=None)
    ap.add_argument("--workdir", default=os.path.join(os.environ.get("TEMP", "."), "accel_decel_fit"))
    a = ap.parse_args()
    if a.self_test:
        sys.exit(self_test())
    sys.path.insert(0, CAL6W)
    import run6 as R  # cal6 harness: frozen net + sumo.exe, read_vissim, routes_xml, profile, pair
    os.makedirs(a.workdir, exist_ok=True)
    pairs = ([tuple(float(x) for x in p.split(":")) for p in a.pairs.split(",")] if a.pairs
             else [(ac, de) for ac in ACCELS for de in DECELS])
    seeds = (1, 2, 3)
    vsm = [s for sd in seeds for s in O.accel_samples(F.vissim_rows(sd))]
    V = free_bins(vsm)
    print("bin stats: accel p50/p95 a<0 p5/p50 per bin 0-5 | 5-10 | 10-15 | 15-20 m/s (leader-free, m/s^2)")
    print(f"VISSIM            {fmt_stats(V)}")
    veh = {sd: R.read_vissim(sd)[0] for sd in seeds}
    jobs = [(ac, de, sd) for ac, de in pairs for sd in seeds]
    with ThreadPoolExecutor(a.jobs) as ex:
        res = list(ex.map(lambda j: replay_samples(R, veh[j[2]], j[2], j[0], j[1], a.emergency_decel, a.workdir), jobs))
    pooled = collections.defaultdict(list)
    for (ac, de, _sd), smp in zip(jobs, res):
        pooled[(ac, de)] += smp
    best = None
    for ac, de in pairs:
        S = free_bins(pooled[(ac, de)])
        na, nd = bins_ok(V, S)
        print(f"accel={ac} decel={de}: accel bins {na}/4, decel bins {nd}/4, total {na + nd}/8")
        print(f"  SUMO            {fmt_stats(S)}")
        if best is None or na + nd > best[0]:
            best = (na + nd, ac, de)
    n, ac, de = best
    line = f"BEST: accel={ac} decel={de} bins_ok={n}/8"
    if a.no_mae:
        print(line)
        return
    m = poisson_mae(R, ac, de, a.emergency_decel, a.workdir, a.jobs)
    print(f"{line}; pooled link MAE {m:.2f} mph vs cal6 baseline {CAL6} ({m - CAL6:+.2f})")


if __name__ == "__main__":
    main()
