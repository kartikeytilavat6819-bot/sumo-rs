"""End-to-end route travel time, VISSIM nosig (seeds 1-3) vs the SUMO per-vehicle replay.

Matching: stable ID (seed, veh_no, entry_time). The replay (replay_nosig_per_vehicle.md) inserts SUMO vehicle id=veh_no
at depart=entry_time, so (seed, veh_no) identifies the pair and entry_time is checked.
Travel time = first row -> last row on the net (connectors count, +0.1 s step as in the replay's link_times).
VISSIM start = entry_time (vehicles seen during warmup have no rows before t=30.1). SUMO start = first FCD row.
Finished = last row earlier than T1-0.5 s. Vehicles unfinished in either run are dropped and counted.
Buses (type 300) are not replayed per vehicle (the replay uses the two fixed pt_ buses of after.rou.xml), so the
bus row matches VISSIM type 300 to the pt_ vehicle with the same entry link, pooled over seeds.

usage: python tools/vissim/route_travel_time.py [--model sg|fm] [--sumo EXE] [--min-n 8] | --self-test
"""
import argparse, collections, importlib.util, os, statistics as st, sys

OC = r"C:\Users\karti\AppData\Local\Temp\opencode"
REPLAY = os.path.join(OC, "replay_nosig", "run.py")
DEFAULT_SUMO = r"C:\Users\karti\sumo-rs-target\debug\sumo.exe"
T1 = 330.0
STEP = 0.1


def spans(rows):
    """rows (t, vid, link, speed) -> {vid: (first_t, last_t, entry_link, exit_link)}; connectors ("int") skipped for links."""
    out = {}
    for t, vid, l, _s in rows:
        a = out.setdefault(vid, [t, t, None, None])
        a[1] = t
        if l != "int":
            if a[2] is None:
                a[2] = l
            a[3] = l
    return {k: tuple(v) for k, v in out.items()}


def pair_times(vspan, sspan, ventry, keys, t_end=T1):
    """keys: list of (vissim_id, sumo_id, group). Returns per-pair-route lists of (tv, ts) and drop counts."""
    groups = collections.defaultdict(list)
    drop = 0
    fin_v = fin_s = 0
    for vid, sid, grp in keys:
        v, s = vspan.get(vid), sspan.get(sid)
        okv = v is not None and v[1] < t_end - 0.5
        oks = s is not None and s[1] < t_end - 0.5
        fin_v += okv
        fin_s += oks
        if not (okv and oks):
            drop += 1
            continue
        tv = v[1] - ventry[vid] + STEP
        ts = s[1] - s[0] + STEP
        groups[grp(v)].append((tv, ts))
    return groups, drop, fin_v, fin_s


def summarize(groups, min_n):
    rows = []
    for (e, x), lst in groups.items():
        if len(lst) < min_n:
            continue
        tv = st.mean(a for a, _ in lst)
        ts = st.mean(b for _, b in lst)
        rows.append((f"{e}->{x}", len(lst), tv, ts, ts - tv, 100.0 * (ts - tv) / tv))
    rows.sort(key=lambda r: -abs(r[4]))
    return rows


def report(rows, extra, fin_v, fin_s, dropped):
    print(f"{'entry->exit':<12} {'n':>4} {'T_vissim':>9} {'T_sumo':>9} {'diff_s':>8} {'diff_%':>7}")
    for name, n, tv, ts, d, p in rows + extra:
        print(f"{name:<12} {n:>4} {tv:>9.1f} {ts:>9.1f} {d:>+8.1f} {p:>+7.1f}")
    print(f"dropped (unfinished in vissim or sumo): {dropped}")
    if not rows:
        print("travel time: n_pairs=0 mean|diff|=nan s (nan %), worst=none nan s; "
              f"finished vissim={fin_v} sumo={fin_s}")
        return None
    md = st.mean(abs(r[4]) for r in rows)
    mp = st.mean(abs(r[5]) for r in rows)
    w = rows[0]
    print(f"travel time: n_pairs={len(rows)} mean|diff|={md:.1f} s ({mp:.1f} %), worst={w[0]} {abs(w[4]):.1f} s; "
          f"finished vissim={fin_v} sumo={fin_s}")
    return mp


def self_test():
    # 3 vehicles on 1->2, SUMO identical but 2 s slower (last row 2 s later)
    def traj(delay):
        rows = []
        for vid, t0 in (("1", 5.0), ("2", 7.0), ("3", 9.0)):
            n = 100
            for i in range(n + 1):
                rows.append((round(t0 + 0.1 * i, 1), vid, "1" if i < 50 else "2", 10.0))
            for i in range(int(delay * 10)):
                rows.append((round(t0 + 0.1 * (n + 1 + i), 1), vid, "2", 5.0))
        return rows
    v, s = traj(0.0), traj(2.0)
    vs, ss = spans(v), spans(s)
    ventry = {k: a[0] for k, a in vs.items()}
    keys = [(k, k, lambda sp: (sp[2], sp[3])) for k in vs]
    g, drop, fv, fs = pair_times(vs, ss, ventry, keys)
    rows = summarize(g, 3)
    assert drop == 0 and len(rows) == 1, (drop, rows)
    name, n, tv, ts, d, p = rows[0]
    assert name == "1->2" and n == 3 and abs(d - 2.0) < 1e-6, rows
    # unfinished vehicle is dropped
    s2 = s + [(329.9, "1", "2", 1.0)]
    g, drop, *_ = pair_times(vs, spans(s2), ventry, keys)
    assert drop == 1
    print(f"self-test OK: 1->2 n=3 T_vissim={tv:.1f} T_sumo={ts:.1f} diff={d:+.1f} s")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--model", default="sg", choices=("sg", "fm"))
    ap.add_argument("--sumo", default=DEFAULT_SUMO)
    ap.add_argument("--min-n", type=int, default=8)
    a = ap.parse_args()
    if a.self_test:
        self_test()
        return 0
    sp = importlib.util.spec_from_file_location("replay_run", REPLAY)
    rr = importlib.util.module_from_spec(sp)
    sys.modules["replay_run"] = rr
    sp.loader.exec_module(rr)
    rr.SUMO = a.sumo
    os.makedirs(os.path.join(rr.HERE, "runs"), exist_ok=True)
    pair_groups = collections.defaultdict(list)
    bus_groups = collections.defaultdict(list)
    dropped = bus_dropped = fin_v = fin_s = 0
    for seed in (1, 2, 3):
        veh, vrows = rr.read_vissim(seed)
        tag, srows, warn, rc, first, nfrom = rr.run(a.model, False, seed, veh)
        print(f"seed {seed}: sumo rc={rc} rows={len(srows)} warnings={len(warn)}", file=sys.stderr)
        vs, ss = spans(vrows), spans(srows)
        ventry = {k: v["entry"] for k, v in veh.items()}
        cars = [(k, k, lambda s_: (s_[2], s_[3])) for k, v in veh.items() if v["type"] != "300"]
        g, d, fv, fs = pair_times(vs, ss, ventry, cars)
        for k, lst in g.items():
            pair_groups[k] += lst
        dropped += d; fin_v += fv; fin_s += fs
        pts = {sp_[2]: k for k, sp_ in ss.items() if k.startswith("pt_")}  # entry link -> pt id
        buses = [(k, pts.get(vs[k][2]), lambda s_: ("bus", "")) for k, v in veh.items()
                 if v["type"] == "300" and k in vs and vs[k][2] in pts]
        g, d, fv, fs = pair_times(vs, ss, ventry, buses)
        for k, lst in g.items():
            bus_groups[k] += lst
        bus_dropped += d
    rows = summarize(pair_groups, a.min_n)
    extra = summarize(bus_groups, 1)
    extra = [(f"bus(300)", n, tv, ts, d, p) for _, n, tv, ts, d, p in extra]
    mp = report(rows, extra, fin_v, fin_s, f"{dropped} cars, {bus_dropped} buses")
    if mp is None:
        return 1
    if mp < 15.0:
        print("PASS: mean |diff| < 15 %")
    else:
        print("FAIL: mean |diff| >= 15 %; largest absolute errors: "
              + ", ".join(f"{r[0]} {abs(r[4]):.1f} s" for r in rows[:3]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
