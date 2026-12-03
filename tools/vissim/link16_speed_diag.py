"""Per-link speed diagnosis (cal6 replay): VISSIM nosig seeds 1-3 vs the cal6 SUMO per-vehicle replay (run6.routes_xml, model sg,
frozen net). Modelled on link17_speed_diag.py; --link picks the link (default 16; 12, 6, 4 use the same script).
Prints speed [mph] per 10 m position bin, per 60 s time slice (window 30-330 s), vehicle count per slice, and the fraction of
samples with speed < 2 mph (queue) for both sources, pooled over the three seeds. Then one DIAG line and a cause label:
  QUEUE_EARLY  SUMO queue fraction exceeds VISSIM's by > 0.1
  QUEUE_LATE   VISSIM queue fraction exceeds SUMO's by > 0.1
  FREE_SPEED   no queue (|diff| <= 0.1), |speed diff| > 3 mph at the worst bin
  OTHER        none of the above
worst_pos_bin / worst_time_slice = start of the bin with the largest |mean speed S - V| (>= 20 samples in both sources).

Repro:
  python tools\\vissim\\link16_speed_diag.py --self-test
  python tools\\vissim\\link16_speed_diag.py --link 16      (also 12, 6, 4)

DIAG lines (paste after the run):
  DIAG link=16 worst_pos_bin=10 worst_time_slice=150 speed_v=25.42 speed_s=9.16 queue_frac_v=0.478 queue_frac_s=0.336
  DIAG link=12 worst_pos_bin=30 worst_time_slice=90 speed_v=22.78 speed_s=13.02 queue_frac_v=0.000 queue_frac_s=0.000
  DIAG link=6 worst_pos_bin=60 worst_time_slice=150 speed_v=30.26 speed_s=15.73 queue_frac_v=0.000 queue_frac_s=0.014
  DIAG link=4 worst_pos_bin=10 worst_time_slice=210 speed_v=21.82 speed_s=25.22 queue_frac_v=0.000 queue_frac_s=0.000
"""
import argparse, collections, csv, os, statistics as st, subprocess, sys, xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

POS_BIN, TIME_BIN, T_START, QUEUE_MPH, MIN_N = 10.0, 60.0, 30.0, 2.0, 20


def binned(samples, key):
    """samples [(t, pos, mph)] -> {bin start: [mph]} for key 'pos' or 'time'."""
    d = collections.defaultdict(list)
    for t, p, s in samples:
        d[int(p // POS_BIN) * POS_BIN if key == "pos" else T_START + int((t - T_START) // TIME_BIN) * TIME_BIN].append(s)
    return d


def queue_frac(samples):
    return sum(s < QUEUE_MPH for _, _, s in samples) / len(samples) if samples else 0.0


def worst(dv, ds):
    """bin with largest |mean S - mean V| among bins with >= MIN_N samples in both -> (bin, mean_v, mean_s) or None."""
    c = [b for b in dv if b in ds and len(dv[b]) >= MIN_N and len(ds[b]) >= MIN_N]
    if not c:
        return None
    b = max(c, key=lambda b: abs(st.mean(ds[b]) - st.mean(dv[b])))
    return b, st.mean(dv[b]), st.mean(ds[b])


def label(qv, qs, speed_diff):
    if qs - qv > 0.1:
        return "QUEUE_EARLY"
    if qv - qs > 0.1:
        return "QUEUE_LATE"
    return "FREE_SPEED" if abs(speed_diff) > 3 else "OTHER"


def self_test():
    sam = [(30.0, 5.0, 10.0), (89.9, 15.0, 1.0), (90.0, 25.0, 30.0)]
    assert dict(binned(sam, "pos")) == {0.0: [10.0], 10.0: [1.0], 20.0: [30.0]}
    assert dict(binned(sam, "time")) == {30.0: [10.0, 1.0], 90.0: [30.0]}
    assert queue_frac(sam) == 1 / 3 and queue_frac([]) == 0.0
    dv = {0.0: [10.0] * 20, 10.0: [20.0] * 20, 20.0: [5.0] * 3}
    ds = {0.0: [12.0] * 20, 10.0: [10.0] * 20, 20.0: [50.0] * 3}
    assert worst(dv, ds) == (10.0, 20.0, 10.0) and worst(dv, {}) is None
    assert label(0.0, 0.2, 0) == "QUEUE_EARLY" and label(0.3, 0.1, 9) == "QUEUE_LATE"
    assert label(0.05, 0.0, -4) == "FREE_SPEED" and label(0.05, 0.0, 2) == "OTHER"
    print("self-test ok")


def read_vissim_pos(R, seed, link):
    return [(round(float(r["t"]), 1), float(r["pos"]), float(r["speed"]))
            for r in csv.DictReader(open(R.OC + rf"\vissim_ref\nosig_seed{seed}_traj.csv", encoding="utf-8"))
            if r["link"] == link and R.T0 - 1e-6 <= float(r["t"]) <= R.T1 + 1e-6]


def run_sumo_pos(R, seed, veh, link, scr):
    """cal6 replay for one seed (same command as run6.run) -> [(t, pos, mph)] on the link, window T0..T1."""
    rp, fp = os.path.join(scr, f"rou_s{seed}.xml"), os.path.join(scr, f"fcd_s{seed}.xml")
    open(rp, "w", encoding="utf-8").write(R.routes_xml(veh, "sg", False)[0])
    p = subprocess.run([R.SUMO, "-n", R.NET, "-r", rp, "-b", "0", "-e", "330", "--step-length", "0.1", "--seed", str(seed),
                        "--fcd-output", fp, "--no-step-log", "--collision.action", "warn"], capture_output=True, text=True)
    assert p.returncode == 0, p.stderr[-500:]
    out = []
    for ts in ET.parse(fp).getroot().iter("timestep"):
        t = round(float(ts.get("time")), 1)
        if not R.T0 - 1e-6 <= t <= R.T1 + 1e-6:
            continue
        for v in ts.iter("vehicle"):
            if v.get("lane").rsplit("_", 1)[0] == link:
                out.append((t, float(v.get("pos")), float(v.get("speed")) * R.MPH))
    os.remove(fp); os.remove(rp)
    return out


def table(title, unit, dv, ds, nseeds=3):
    print(f"\n{title}: mean speed [mph] (n samples; vehicles/s = n/10/seeds for slices)")
    print(f"{unit:>9s} {'VISSIM':>8s} {'SUMO':>8s} {'S-V':>7s} {'n_V':>6s} {'n_S':>6s}")
    for b in sorted(set(dv) | set(ds)):
        v, s = dv.get(b, []), ds.get(b, [])
        mv, ms = (st.mean(v) if v else float("nan")), (st.mean(s) if s else float("nan"))
        print(f"{b:9.0f} {mv:8.2f} {ms:8.2f} {ms - mv:+7.2f} {len(v):6d} {len(s):6d}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--link", default="16")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    sys.path.insert(0, os.path.join(os.environ["TEMP"], "opencode", "cal6w"))
    import run6 as R
    scr = os.path.join(R.OC, "link_diag_scratch")
    os.makedirs(scr, exist_ok=True)
    seeds = (1, 2, 3)
    V = [read_vissim_pos(R, s, a.link) for s in seeds]
    vis = {s: R.read_vissim(s)[0] for s in seeds}
    with ThreadPoolExecutor(3) as ex:
        S = list(ex.map(lambda s: run_sumo_pos(R, s, vis[s], a.link, scr), seeds))
    sv, ss = [x for l in V for x in l], [x for l in S for x in l]
    assert sv and ss, f"no samples on link {a.link}: VISSIM {len(sv)}, SUMO {len(ss)}"
    table(f"link {a.link} by position (10 m bins), seeds 1-3 pooled", "pos m", binned(sv, "pos"), binned(ss, "pos"))
    tv, ts = binned(sv, "time"), binned(ss, "time")
    table(f"link {a.link} by time (60 s slices), seeds 1-3 pooled", "slice s", tv, ts)
    print(f"\nvehicle count per slice (distinct sample-seconds/10 = vehicle-seconds on link; mean vehicles = n/(600 steps*3 seeds))")
    for b in sorted(set(tv) | set(ts)):
        print(f"{b:9.0f}  VISSIM {len(tv.get(b, [])) / 10 / 3 / TIME_BIN:6.2f}  SUMO {len(ts.get(b, [])) / 10 / 3 / TIME_BIN:6.2f}")
    qv, qs = queue_frac(sv), queue_frac(ss)
    print(f"\nqueue fraction (speed < {QUEUE_MPH} mph): VISSIM {qv:.3f}  SUMO {qs:.3f}")
    wp, wt = worst(binned(sv, "pos"), binned(ss, "pos")), worst(tv, ts)
    assert wp and wt, "no bin with enough samples in both sources"
    cause = label(qv, qs, wp[2] - wp[1])
    print(f"DIAG link={a.link} worst_pos_bin={wp[0]:.0f} worst_time_slice={wt[0]:.0f} speed_v={wp[1]:.2f} speed_s={wp[2]:.2f} "
          f"queue_frac_v={qv:.3f} queue_frac_s={qs:.3f}")
    print(f"CAUSE {cause}: link {a.link} " + {
        "QUEUE_EARLY": "SUMO queues more than VISSIM.", "QUEUE_LATE": "VISSIM queues more than SUMO.",
        "FREE_SPEED": "no queue, free-flow speed differs at the worst bin.",
        "OTHER": "no queue and speed differences are small."}[cause])


if __name__ == "__main__":
    main()
