"""Free-flow speed distribution, VISSIM vs SUMO replay, per vehicle type (100/190/200), seeds 1-3, signals off.

Sample = (vehicle, 0.1 s row) with: on a real link (no connector / internal lane), no leader on the same
link+lane within 60 m (front-to-front distance; a leader on the next link is not considered, same rule on both
sides), at least 10 m from either end of the link (link length = true-scale net.xml lane length, both sides),
t in [30.1, 330.0], type != 300 (buses are still leaders). Samples are pooled over the 3 seeds per type.

SUMO side: VISSIM's own departures replayed per vehicle (secure-gap vTypes, `vissimW74=true`) by reusing
%TEMP%/opencode/replay_nosig/run.py (read_vissim, routes_xml) with the existing debug sumo.exe (not rebuilt).

  python tools/vissim/free_speed_ks.py            # run SUMO for seeds 1-3, compare
  python tools/vissim/free_speed_ks.py --self-test
"""
import argparse, bisect, collections, csv, importlib.util, math, os, random, subprocess, sys
import xml.etree.ElementTree as ET

MPH = 2.2369362920544
FT = 0.3048
OC = os.environ.get("OC_DIR", r"C:\Users\karti\AppData\Local\Temp\opencode")
RUN_PY = os.path.join(OC, "replay_nosig", "run.py")
NET = os.path.join(OC, "p1demand", "frozen", "net.xml")
SUMO_DEFAULT = r"C:\Users\karti\sumo-rs-target\debug\sumo.exe"
T0, T1 = 30.1, 330.0
LEADER_GAP, END_MARGIN, PASS_D = 60.0, 10.0, 0.2
TYPES = ("100", "190", "200")


def ks_2samp(a, b):
    """two-sample Kolmogorov-Smirnov D = sup |F_a - F_b| (ties handled by evaluating at every distinct value)."""
    a, b = sorted(a), sorted(b)
    na, nb = len(a), len(b)
    if not na or not nb:
        return float("nan")
    d = 0.0
    for x in sorted(set(a) | set(b)):
        d = max(d, abs(bisect.bisect_right(a, x) / na - bisect.bisect_right(b, x) / nb))
    return d


def pct(xs, q):
    """linear-interpolation percentile (numpy default), xs sorted."""
    if not xs:
        return float("nan")
    k = (len(xs) - 1) * q / 100.0
    lo = int(math.floor(k)); hi = min(lo + 1, len(xs) - 1)
    return xs[lo] + (xs[hi] - xs[lo]) * (k - lo)


def mean_sd(xs):
    n = len(xs)
    if n == 0:
        return float("nan"), float("nan")
    m = sum(xs) / n
    return m, (math.sqrt(sum((x - m) ** 2 for x in xs) / (n - 1)) if n > 1 else 0.0)


def self_test():
    rng = random.Random(12345)
    a = [rng.gauss(0, 1) for _ in range(4000)]
    b = [rng.gauss(0, 1) for _ in range(4000)]
    c = [rng.gauss(3, 1) for _ in range(4000)]
    d_same, d_shift = ks_2samp(a, b), ks_2samp(a, c)
    print(f"self-test: same-distribution D={d_same:.4f} (need < 0.05); shifted by 3 sd D={d_shift:.4f} (need > 0.8)")
    assert ks_2samp([1, 2, 3], [1, 2, 3]) == 0.0 and ks_2samp([1, 2], [3, 4]) == 1.0
    ok = d_same < 0.05 and d_shift > 0.8
    print("self-test " + ("PASS" if ok else "FAIL"))
    return 0 if ok else 1


def lane_lengths():
    """link -> length [m] (lane 0 of each non-internal edge)."""
    out = {}
    for lane in ET.parse(NET).getroot().iter("lane"):
        lid = lane.get("id")
        if not lid.startswith(":"):
            out.setdefault(lid.rsplit("_", 1)[0], float(lane.get("length")))
    return out


def free_samples(rows, length):
    """rows: (t, vid, link, lane, pos_m, speed_mph, vtype). Returns {vtype: [speed_mph]} of free samples."""
    by = collections.defaultdict(list)  # (t, link, lane) -> [(pos, vid, speed, vtype)]
    for t, vid, link, lane, pos, spd, vt in rows:
        if link is not None:
            by[(t, link, lane)].append((pos, vid, spd, vt))
    out = collections.defaultdict(list)
    for (t, link, lane), vs in by.items():
        if not (T0 - 1e-6 <= t <= T1 + 1e-6) or link not in length:
            continue
        vs.sort()
        L = length[link]
        for i, (pos, vid, spd, vt) in enumerate(vs):
            if vt not in TYPES:
                continue
            if pos < END_MARGIN or pos > L - END_MARGIN:
                continue
            if i + 1 < len(vs) and vs[i + 1][0] - pos < LEADER_GAP:
                continue
            out[vt].append(spd)
    return out


def vissim_rows(seed):
    rows = []
    for r in csv.DictReader(open(os.path.join(OC, "vissim_ref", f"nosig_seed{seed}_traj.csv"), encoding="utf-8")):
        l = r["link"]
        link = None if int(l) >= 10000 else l
        rows.append((round(float(r["t"]), 1), r["veh_no"], link, r["lane"], float(r["pos"]) * FT,
                     float(r["speed"]), r["veh_type"]))
    return rows


def sumo_rows(seed, run, sumo, workdir):
    veh, _ = run.read_vissim(seed)
    xml, _n = run.routes_xml(veh, "sg", False)
    rp, fp = os.path.join(workdir, f"rou_sg_s{seed}.xml"), os.path.join(workdir, f"fcd_sg_s{seed}.xml")
    open(rp, "w", encoding="utf-8").write(xml)
    p = subprocess.run([sumo, "-n", NET, "-r", rp, "-b", "0", "-e", "330", "--step-length", "0.1", "--seed", str(seed),
                        "--fcd-output", fp, "--no-step-log", "--collision.action", "warn"], capture_output=True, text=True)
    if p.returncode != 0:
        sys.exit(f"sumo failed for seed {seed}: {p.stderr[-500:]}")
    rows = []
    for _ev, el in ET.iterparse(fp, events=("end",)):
        if el.tag != "timestep":
            continue
        t = round(float(el.get("time")), 1)
        for v in el.iter("vehicle"):
            lane = v.get("lane")
            if lane.startswith(":"):
                link, ln = None, None
            else:
                link, ln = lane.rsplit("_", 1)
            vt = v.get("type", "")
            # vissim_<type>_50 -> <type>; buses (pt_*, type 300) are leaders only
            vt = vt.split("_")[1] if vt.startswith("vissim_") and not v.get("id").startswith("pt_") else "300"
            rows.append((t, v.get("id"), link, ln, float(v.get("pos")), float(v.get("speed")) * MPH, vt))
        el.clear()
    os.remove(fp)
    return rows


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--sumo", default=SUMO_DEFAULT)
    ap.add_argument("--seeds", default="1,2,3")
    ap.add_argument("--workdir", default=os.path.join(os.environ.get("TEMP", "."), "free_speed_ks"))
    a = ap.parse_args()
    if a.self_test:
        sys.exit(self_test())
    spec = importlib.util.spec_from_file_location("replay_run", RUN_PY)
    run = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(run)
    os.makedirs(a.workdir, exist_ok=True)
    length = lane_lengths()
    V, S = collections.defaultdict(list), collections.defaultdict(list)
    for seed in (int(s) for s in a.seeds.split(",")):
        for vt, xs in free_samples(vissim_rows(seed), length).items():
            V[vt] += xs
        for vt, xs in free_samples(sumo_rows(seed, run, a.sumo, a.workdir), length).items():
            S[vt] += xs
    print(f"{'type':>4} {'n_vissim':>8} {'n_sumo':>7}  {'mean_v':>6} {'mean_s':>6}  {'sd_v':>5} {'sd_s':>5}  "
          f"{'p5_v':>5} {'p50_v':>5} {'p95_v':>5} | {'p5_s':>5} {'p50_s':>5} {'p95_s':>5}  {'KS_D':>6}")
    worst, wt, sdv, sds = -1.0, "-", [], []
    for t in TYPES:
        v, s = sorted(V[t]), sorted(S[t])
        (mv, sv), (ms, ss) = mean_sd(v), mean_sd(s)
        d = ks_2samp(v, s)
        print(f"{t:>4} {len(v):8d} {len(s):7d}  {mv:6.2f} {ms:6.2f}  {sv:5.2f} {ss:5.2f}  "
              f"{pct(v, 5):5.1f} {pct(v, 50):5.1f} {pct(v, 95):5.1f} | {pct(s, 5):5.1f} {pct(s, 50):5.1f} {pct(s, 95):5.1f}  {d:6.3f}")
        if d > worst or math.isnan(d):
            worst, wt = d, t
        sdv.append((len(v), sv)); sds.append((len(s), ss))
    allv, alls = [x for t in TYPES for x in V[t]], [x for t in TYPES for x in S[t]]
    ratio = mean_sd(alls)[1] / mean_sd(allv)[1] if allv and alls else float("nan")
    print(f"free-speed KS: worst D={worst:.3f} type={wt}; sd ratio SUMO/VISSIM = {ratio:.2f}")
    if worst < PASS_D:
        print("PASS (every type D < 0.2)")
    else:
        side = ("about as wide (location shift, not width)" if abs(ratio - 1) < 0.1
                else "too narrow" if ratio < 1 else "too wide")
        print(f"FAIL (worst D >= 0.2): SUMO speed distribution is {side}; pooled sd SUMO {mean_sd(alls)[1]:.2f} mph vs "
              f"VISSIM {mean_sd(allv)[1]:.2f} mph (means {mean_sd(alls)[0]:.2f} vs {mean_sd(allv)[0]:.2f})")


if __name__ == "__main__":
    main()
