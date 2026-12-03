"""Classify the VISSIM same-lane overlap rows (gap < 0) found by ttc_distribution.py (nosig seeds 1-3, t 30.1-330 s).

Pairing is identical to ttc_distribution.py (link < 10000, per 0.1 s row, vehicles of one lane label sorted by (pos, id),
gap = leader pos - leader length - follower pos, lengths from the VISSIM type table). Every overlap row gets exactly one
class, tested in this order:
  lane   (a) either vehicle's lane label (same link) differs at some sample within +-2 s of the row
  length (b) gap >= 0 if the leader's length is taken from another VISSIM type (100/190/200/300); the follower's length does
             not enter the front-bumper gap formula
  bus    (c) either vehicle is a PT bus (type 300). Stop-lane membership is not in the trajectory CSV
             (shortcut: bus stop lanes unknown, add when the stop table is exported)
  genuine(d) none of the above
Prints the class (d) rows and `OVERLAP: lane-artifact=<n> length=<n> bus=<n> genuine=<n>`.

Usage: python tools/vissim/vissim_overlap_rows.py [--self-test]
"""
import collections, csv, os, sys

OC = r"C:\Users\karti\AppData\Local\Temp\opencode"
T0, T1 = 30.1, 330.0
VIS_LEN = {"100": 4.483, "190": 6.041, "200": 15.179, "300": 12.135}
DEFAULT_LEN = 5.0
BUS = "300"


def classify(row, lane_at):
    """row = (seed, link, lane, t, fid, lid, gap, ftype, ltype, fpos, lpos); lane_at(seed, vid, t) -> lane label or None."""
    seed, link, lane, t, fid, lid, gap, ft, lt, fp, lp = row
    for vid in (fid, lid):
        for k in range(-20, 21):
            other = lane_at(seed, vid, round(t + k / 10.0, 1))
            if other is not None and other.rsplit("-", 1)[0] == str(link) and other != lane:
                return "lane"
    own = VIS_LEN.get(lt, DEFAULT_LEN)
    if any(lp - L - fp >= 0 for L in VIS_LEN.values() if L != own):
        return "length"
    if ft == BUS or lt == BUS:
        return "bus"
    return "genuine"


def overlap_rows(seed, lanes):
    steps = collections.defaultdict(list)
    for r in csv.DictReader(open(OC + rf"\vissim_ref\nosig_seed{seed}_traj.csv", encoding="utf-8")):
        t = round(float(r["t"]), 1)
        lanes[(seed, r["veh_no"], t)] = r["lane"]
        if int(r["link"]) < 10000 and T0 - 1e-6 <= t <= T1 + 1e-6:
            steps[t].append((r["lane"], float(r["pos"]), r["veh_type"], r["veh_no"], r["link"]))
    out = []
    for t in sorted(steps):
        by = collections.defaultdict(list)
        for v in steps[t]:
            by[v[0]].append(v)
        for lane, vs in by.items():
            vs.sort(key=lambda v: (v[1], v[3]))  # determinism: ties in pos broken by id
            for f, l in zip(vs, vs[1:]):
                gap = l[1] - VIS_LEN.get(l[2], DEFAULT_LEN) - f[1]
                if gap < 0:
                    out.append((seed, f[4], lane, t, f[3], l[3], gap, f[2], l[2], f[1], l[1]))
    return out


def self_test():
    lanes = {(1, "F", 10.0): "7-1", (1, "F", 11.0): "7-2", (1, "F", 9.0): "7-1"}
    la = lambda s, v, t: lanes.get((s, v, t))
    base = (1, "7", "7-1", 10.0, "F", "L", -1.0, "100", "100", 50.0, 50.0 + 4.483 - 1.0)
    assert classify(base, la) == "lane"
    row = lambda fp, lp, lt, ft="100": (1, "7", "7-1", 50.0, "F2", "L2", lp - VIS_LEN[lt] - fp, ft, lt, fp, lp)
    assert classify(row(50.0, 56.0, "200"), la) == "length"   # leader 6 m ahead: gap -9.18 with 200, >= 0 with 100
    assert classify(row(50.0, 52.0, "300", "100"), la) == "bus"  # needs < 4.483 m of room: no type fits
    assert classify(row(50.0, 52.0, "100"), la) == "genuine"
    print("self-test ok")


if __name__ == "__main__":
    if "--self-test" in sys.argv:
        self_test(); sys.exit(0)
    lanes = {}
    rows = [r for s in (1, 2, 3) for r in overlap_rows(s, lanes)]
    la = lambda s, v, t: lanes.get((s, v, t))
    cnt = collections.Counter()
    print(f"overlap rows: {len(rows)}")
    for r in rows:
        c = classify(r, la)
        cnt[c] += 1
        if c == "genuine":
            print(f"  seed {r[0]} link {r[1]} lane {r[2]} t={r[3]:.1f} follower {r[4]} leader {r[5]}: gap {r[6]:.2f} m")
    print(f"OVERLAP: lane-artifact={cnt['lane']} length={cnt['length']} bus={cnt['bus']} genuine={cnt['genuine']}")
