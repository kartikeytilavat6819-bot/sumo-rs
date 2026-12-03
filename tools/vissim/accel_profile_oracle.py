"""Acceleration / deceleration profile, VISSIM vs SUMO replay, nosig seeds 1-3 (t in 30.1-330 s, buses excluded).

a = dv/dt per vehicle on consecutive 0.1 s rows [m/s^2]. Binned by mean speed of the two rows (0-5, 5-10, 10-15,
15-20, >20 m/s) and by phase (leader-free vs following: leader on the same link+lane within 40 m front-to-front;
rows on connectors/internal lanes have no link and are in the bin totals only, phase "n/a").
Loading and replay are reused from free_speed_ks.py (vissim_rows, sumo_rows, run.py of replay_nosig, existing sumo.exe).

  python tools/vissim/accel_profile_oracle.py
  python tools/vissim/accel_profile_oracle.py --self-test
"""
import argparse, collections, importlib.util, math, os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import free_speed_ks as F

DT = 0.1
FOLLOW_GAP = 40.0
BINS = ((0, 5), (5, 10), (10, 15), (15, 20), (20, 1e9))
TOL = 0.25
NEED = 4


def bin_index(v):
    """bin of speed v [m/s]: [lo, hi); the last bin is open ended."""
    for i, (lo, hi) in enumerate(BINS):
        if lo <= v < hi:
            return i
    return None


def accel_samples(rows):
    """rows: (t, vid, link, lane, pos_m, speed_mph, vtype). Returns [(bin, phase, a)] with phase in free/follow/n/a."""
    by = collections.defaultdict(list)
    for t, vid, link, lane, pos, spd, vt in rows:
        if link is not None:
            by[(t, link, lane)].append((pos, vid))
    for vs in by.values():
        vs.sort()
    leader = {}
    for (t, link, lane), vs in by.items():
        for i, (pos, vid) in enumerate(vs):
            leader[(t, vid)] = (vs[i + 1][0] - pos) if i + 1 < len(vs) else None
    tr = collections.defaultdict(list)
    for t, vid, link, lane, pos, spd, vt in rows:
        if vt == "300" or not (F.T0 - 1e-6 <= t <= F.T1 + 1e-6):
            continue
        tr[vid].append((t, spd / F.MPH, link))
    out = []
    for vid, s in tr.items():
        s.sort()
        for (t0, v0, l0), (t1, v1, l1) in zip(s, s[1:]):
            if abs((t1 - t0) - DT) > 1e-6:
                continue
            b = bin_index((v0 + v1) / 2.0)
            if b is None:
                continue
            if l0 is None or l1 is None:
                ph = "n/a"
            else:
                g = leader.get((t0, vid))
                ph = "follow" if (g is not None and g < FOLLOW_GAP) else "free"
            out.append((b, ph, (v1 - v0) / DT))
    return out


def stats(samples):
    a = sorted(x for x in samples if x > 0)
    d = sorted(x for x in samples if x < 0)
    return (F.pct(a, 50), F.pct(a, 95), F.pct(d, 5), F.pct(d, 50))


def self_test():
    # one car, constant a = 1.5 m/s^2 from 0 m/s, on one link, alone; speeds in mph as the loaders deliver
    rows, v, pos = [], 0.0, 0.0
    for k in range(200):
        t = round(30.1 + k * 0.1, 1)
        rows.append((t, "1", "5", "5-1", pos, v * F.MPH, "100"))
        v += 1.5 * DT
        pos += v * DT
    smp = accel_samples(rows)
    assert smp and all(abs(a - 1.5) < 1e-9 for _, _, a in smp), "differencing"
    assert {b for b, _, _ in smp} == {0, 1, 2, 3, 4}, {b for b, _, _ in smp}  # v reaches ~29.9 m/s
    print("self-test: constant a=1.5 recovered, phases", sorted({p for _, p, _ in smp}))
    assert bin_index(0) == 0 and bin_index(4.99) == 0 and bin_index(5) == 1 and bin_index(20) == 4 and bin_index(40) == 4
    # decel + leader-within-40 m classification + bus exclusion + gap in time is skipped
    r2 = [(30.1, "a", "5", "5-1", 10.0, 10 * F.MPH, "100"), (30.2, "a", "5", "5-1", 11.0, 9 * F.MPH, "100"),
          (30.1, "b", "5", "5-1", 30.0, 10 * F.MPH, "100"), (30.2, "b", "5", "5-1", 31.0, 10 * F.MPH, "100"),
          (30.1, "c", "5", "5-1", 90.0, 10 * F.MPH, "300"), (30.2, "c", "5", "5-1", 91.0, 5 * F.MPH, "300"),
          (30.4, "a", "5", "5-1", 12.0, 9 * F.MPH, "100")]
    s2 = accel_samples(r2)
    assert len(s2) == 2, s2
    sa = [x for x in s2 if x[2] != 0][0]
    assert sa[1] == "follow" and abs(sa[2] + 10.0) < 1e-9 and sa[0] == 1
    print("self-test PASS")
    return 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--sumo", default=F.SUMO_DEFAULT)
    ap.add_argument("--seeds", default="1,2,3")
    ap.add_argument("--workdir", default=os.path.join(os.environ.get("TEMP", "."), "accel_profile_oracle"))
    a = ap.parse_args()
    if a.self_test:
        sys.exit(self_test())
    spec = importlib.util.spec_from_file_location("replay_run", F.RUN_PY)
    run = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(run)
    os.makedirs(a.workdir, exist_ok=True)
    V, S = [], []
    for seed in (int(s) for s in a.seeds.split(",")):
        V += accel_samples(F.vissim_rows(seed))
        S += accel_samples(F.sumo_rows(seed, run, a.sumo, a.workdir))

    def row(label, vs, ss):
        sv, ss_ = stats(vs), stats(ss)
        return (f"{label}: n {len(vs)}/{len(ss)}, accel p50/p95 {sv[0]:.2f}/{sv[1]:.2f} {ss_[0]:.2f}/{ss_[1]:.2f}, "
                f"decel p5/p50 {sv[2]:.2f}/{sv[3]:.2f} {ss_[2]:.2f}/{ss_[3]:.2f}"), sv, ss_

    fails, ok = [], 0
    for i, (lo, hi) in enumerate(BINS):
        hi_s = ">20" if hi > 1e8 else str(hi)
        lab = f"bin {lo}-{hi_s} m/s" if hi < 1e8 else "bin >20 m/s"
        vs = [x for b, _, x in V if b == i]
        ss = [x for b, _, x in S if b == i]
        txt, sv, ss_ = row(lab, vs, ss)
        print(txt)
        r = ss_[1] / sv[1] if sv[1] and not math.isnan(sv[1]) and not math.isnan(ss_[1]) else float("nan")
        if abs(r - 1) <= TOL:
            ok += 1
        else:
            fails.append(f"{lo}-{hi_s} (S/V p95 ratio {r:.2f})")
    for ph in ("free", "follow"):
        for i, (lo, hi) in enumerate(BINS):
            vs = [x for b, p, x in V if b == i and p == ph]
            ss = [x for b, p, x in S if b == i and p == ph]
            print("  " + row(f"{ph} {lo}-{'>20' if hi > 1e8 else hi}", vs, ss)[0])
    if ok >= NEED:
        print(f"PASS accel p95 within 25 % in {ok}/5 bins" + (f" (outside: {'; '.join(fails)})" if fails else ""))
    else:
        print(f"FAIL accel p95 within 25 % in {ok}/5 bins; failing: {'; '.join(fails)}")


if __name__ == "__main__":
    main()
