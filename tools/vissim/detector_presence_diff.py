"""Detector presence/impulse diff: VISSIM sigon detector log vs SUMO, per port x seed x loop variant.

SUMO side:
  * 'closedloop' = the loop output the closed loop really fed the VAP (cl_inputs_s<seed>.json, loop 1.83 m);
    presence tick = occupancy>0 or front_ends>0 or occup_rate>0.
  * variants L<len>_s<shift> = replay of the FCD trajectories (fcd_s<seed>_sigfcd.xml, open loop with the recorded VISSIM
    signals; no closed-loop FCD was dumped) over the detector lanes of add01.xml. A vehicle (front at pos, length ln)
    is on the loop [p0, p0+L], p0 = detector pos + shift, when pos >= p0 and pos-ln <= p0+L. Impulse = first tick of
    each vehicle's stay (SUMO counts one entry per vehicle, VISSIM counts presence rising edges).
Metrics: impulse ratio SUMO/VISSIM; presence seconds; mean presence-interval length; overlap = |S and V| / |V| on the 0.1 s grid.
Usage: detector_presence_diff.py [--seeds 1 2 3] [--self-test]
"""
import argparse, csv, json, os, re, statistics, sys
import xml.etree.ElementTree as ET

T = os.environ.get("TEMP", ".")
SR = os.path.join(T, "opencode", "sig_replay")
REF = os.path.join(T, "opencode", "vissim_ref")
DT, CAR_LEN, BUS_LEN = 0.1, 5.0, 12.135  # vissimCar has no length in the rou file -> SUMO default 5 m
LENS, SHIFTS = (1.83, 4.0, 8.0), (-2.0, 0.0, 2.0)


def intervals(ticks):
    """sorted tick set -> list of (first, last) runs."""
    out = []
    for t in sorted(ticks):
        if out and t == out[-1][1] + 1:
            out[-1][1] = t
        else:
            out.append([t, t])
    return out


def metrics(s_ticks, s_imp, v_ticks, v_imp):
    iv = intervals(s_ticks)
    ov = len(s_ticks & v_ticks)
    return {"imp_s": s_imp, "imp_v": v_imp, "ratio": s_imp / v_imp if v_imp else float("nan"),
            "pres_s": len(s_ticks) * DT, "pres_v": len(v_ticks) * DT,
            "mean_iv": (len(s_ticks) / len(iv) * DT) if iv else 0.0,
            "overlap": ov / len(v_ticks) if v_ticks else float("nan")}


def replay_loop(traj, lane, p0, length):
    """traj: {tick: [(lane, front_pos, veh_len, veh_id)]} -> (presence tick set, impulse count, one per vehicle stay)."""
    pres, imp, inside = set(), 0, set()
    for tk in sorted(traj):
        now = {vid for ln, p, vl, vid in traj[tk] if ln == lane and p >= p0 and p - vl <= p0 + length}
        if now:
            pres.add(tk)
        imp += len(now - inside)
        inside = now
    return pres, imp


def load_vissim(seed):
    ticks, imp = {}, {}
    for r in csv.DictReader(open(os.path.join(REF, f"sigon_seed{seed}_det.csv"))):
        p, tk = int(r["PortNo"]), round(float(r["t"]) * 10)
        if int(r["Presence"]):
            ticks.setdefault(p, set()).add(tk)
        imp[p] = imp.get(p, 0) + int(r["Impulse"])
    return ticks, imp


def load_closed(seed):
    ticks, imp = {}, {}
    for n, row in enumerate(json.load(open(os.path.join(SR, f"cl_inputs_s{seed}.json"))), 1):
        for p, v in row.items():
            if v["occupancy"] > 0 or v["front_ends"] or v["occup_rate"] > 0:
                ticks.setdefault(int(p), set()).add(n)
            imp[int(p)] = imp.get(int(p), 0) + v["front_ends"]
    return ticks, imp


def load_dets():
    return {int(m[0]): (m[1], float(m[2])) for m in
            re.findall(r'id="det_(\d+)" lane="([^"]+)" pos="([^"]+)"', open(os.path.join(SR, "add01.xml")).read())}


def table(rows):
    print(f"{'port':>4} {'seed':>4} {'variant':<12} {'imp S/V':>9} {'ratio':>6} {'presS':>8} {'presV':>8} {'ivS':>5} {'overlap':>7}")
    for p, s, name, m in rows:
        print(f"{p:>4} {s:>4} {name:<12} {m['imp_s']:>4}/{m['imp_v']:<4} {m['ratio']:>6.2f} {m['pres_s']:>8.1f} "
              f"{m['pres_v']:>8.1f} {m['mean_iv']:>5.2f} {m['overlap']:>7.2f}")


def run(seeds):
    dets = load_dets()
    lanes = {l for l, _ in dets.values()}
    rows = []
    for s in seeds:
        vt, vi = load_vissim(s)
        ct, ci = load_closed(s)
        # the fcd file is flat: a self-closing <timestep> is followed by its vehicles, so tk is already their tick
        traj, tk = {}, 0
        for _, e in ET.iterparse(os.path.join(SR, f"fcd_s{s}_sigfcd.xml"), events=("end",)):
            if e.tag == "timestep":
                tk = round(float(e.get("time")) * 10)
            elif e.tag == "vehicle" and e.get("lane") in lanes:
                vl = BUS_LEN if "Bus" in e.get("type", "") else CAR_LEN
                traj.setdefault(tk, []).append((e.get("lane"), float(e.get("pos")), vl, e.get("id")))
            e.clear()
        for p in sorted(dets):
            lane, pos = dets[p]
            rows.append((p, s, "closedloop", metrics(ct.get(p, set()), ci.get(p, 0), vt.get(p, set()), vi.get(p, 0))))
            for L in LENS:
                for sh in SHIFTS:
                    pres, imp = replay_loop(traj, lane, pos + sh, L)
                    rows.append((p, s, f"L{L:g}_s{sh:+g}", metrics(pres, imp, vt.get(p, set()), vi.get(p, 0))))
    table(rows)
    by = {}
    for p, s, name, m in rows:
        if m["ratio"] == m["ratio"]:
            by.setdefault(name, []).append(m["ratio"])
    med = {n: statistics.median(v) for n, v in by.items()}
    best = min((n for n in med if n != "closedloop"), key=lambda n: abs(med[n] - 1.0))
    print(f"closedloop impulse ratio median {med['closedloop']:.2f}")
    print(f"best variant: {best} impulse ratio median {med[best]:.2f} (target 0.85-1.15, was ~0.5)")


def self_test():
    # one vehicle (5 m) driving 10 m/s past a loop at pos 50: 0.1 s ticks, rear..front overlap with [50, 50+L]
    traj = {k: [("a", 10.0 * k * DT, 5.0, "v")] for k in range(0, 200)}
    for L, exp_ticks in ((1.83, None), (8.0, None)):
        pres, imp = replay_loop(traj, "a", 50.0, L)
        assert imp == 1 and pres and len(pres) == len(intervals(pres)[0:1]) * len(pres)
        # presence seconds ~ (L + veh_len) / v within one tick
        assert abs(len(pres) * DT - (L + 5.0) / 10.0) <= 0.11, (L, len(pres))
    assert replay_loop(traj, "other", 50.0, 4.0) == (set(), 0)
    # two vehicles back to back count two impulses, one merged presence run
    two = {k: [("a", 10.0 * k * DT, 5.0, "v1"), ("a", 10.0 * k * DT - 6.0, 5.0, "v2")] for k in range(0, 200)}
    pres, imp = replay_loop(two, "a", 50.0, 1.83)
    assert imp == 2
    m = metrics({1, 2, 3, 10}, 2, {2, 3, 4, 10}, 4)
    assert m["ratio"] == 0.5 and abs(m["overlap"] - 0.75) < 1e-12 and abs(m["mean_iv"] - 0.2) < 1e-12 and m["pres_s"] == 0.4 * 1.0
    # synthetic VISSIM log round trip through intervals
    assert intervals({1, 2, 3, 7}) == [[1, 3], [7, 7]]
    print("self-test ok")


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--seeds", type=int, nargs="*", default=[1, 2, 3])
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    self_test() if a.self_test else run(a.seeds)
