"""Sweep each SUMO detector's position (-6..+6 m) against sigon_seed{N}_det.csv front-end ticks, then rerun the VAP closed loop.

Open loop: replay_s{N}_stop.rou.xml on sig_stop.net.xml with TLS "1" forced to the recorded VISSIM SG states (as in
vap_closed_loop.py, 1-tick delay), one scratch additional file per offset holding all 8 loops moved by that offset.
SUMO front_end tick = tick of each induction-loop vehicle entry; VISSIM = ticks with Impulse=1. Events are matched in
order within 3 s; per port median and RMS of (SUMO - VISSIM) ticks over seeds 1-3. Best per-port offset (min RMS) is then
fed to vap_closed_loop.run_seed (scratch dir copy of SR with the shifted add01.xml).
Usage: detector_offset_sweep.py [--seeds 1 2 3] [--self-test]
"""
import argparse, csv, math, os, re, shutil, statistics, sys
import xml.etree.ElementTree as ET

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import vap_closed_loop as vcl
from vap_closed_loop import N, DT, REF, SR

OFFSETS = list(range(-6, 7))
WIN = 30  # 3 s in ticks
SCR = os.path.join(os.environ.get("TEMP", "."), "opencode", "det_offset_sweep")


def match(sim, vis, win=WIN):
    """in-order matching of two sorted tick lists; returns [sim - vis] of paired events (|diff| <= win)."""
    i = j = 0
    out = []
    while i < len(sim) and j < len(vis):
        d = sim[i] - vis[j]
        if abs(d) <= win:
            out.append(d); i += 1; j += 1
        elif d < 0:
            i += 1
        else:
            j += 1
    return out


def stats(d):
    if not d:
        return float("nan"), float("nan")
    return statistics.median(d), math.sqrt(sum(x * x for x in d) / len(d))


def lane_lengths(net):
    return {l.get("id"): float(l.get("length")) for l in ET.parse(net).getroot().iter("lane")}


def read_loops(add):
    """port -> (lane, pos, length, raw attrs) from add01.xml."""
    out = {}
    for l in ET.parse(add).getroot().iter("inductionLoop"):
        out[int(l.get("id").split("_")[1])] = (l.get("lane"), float(l.get("pos")), float(l.get("length")))
    return out


def write_add(path, loops, lens, off):
    """off: {port: metres}; positions clamped into the lane."""
    with open(path, "w") as f:
        f.write("<additional>\n")
        for p, (lane, pos, ln) in loops.items():
            q = min(max(pos + off.get(p, 0.0), 0.1), lens[lane] - ln - 0.1) if lens[lane] > ln + 0.3 else pos
            f.write(f'<inductionLoop id="det_{p}" lane="{lane}" pos="{q:.6f}" length="{ln}" period="0.1" file="det_out.xml"/>\n')
        f.write("</additional>\n")


def vissim_fe(seed):
    out = {}
    for r in csv.DictReader(open(os.path.join(REF, f"sigon_seed{seed}_det.csv"))):
        if int(r["Impulse"]):
            out.setdefault(int(r["PortNo"]), []).append(round(float(r["t"]) * 10))
    return {p: sorted(v) for p, v in out.items()}


def open_loop(seed, add, sumo_exe, ports):
    import traci
    net = os.path.join(SR, "sig_stop.net.xml")
    groups = [int(x) for x in re.search(r'key="vissim.linkGroups" value="([^"]*)"', open(net).read()).group(1).split()]
    vis = vcl.vissim_states(seed)
    ch = {"GREEN": "G", "AMBER": "y", "RED": "r", "REDAMBER": "u"}
    label = f"sw{seed}_{os.getpid()}"
    traci.start([sumo_exe, "-n", net, "-r", os.path.join(SR, f"replay_s{seed}_stop.rou.xml"), "-a", add, "--step-length", "0.1",
                 "--seed", str(seed), "--no-step-log", "true", "--no-warnings", "true"], label=label)
    fe = {p: [] for p in ports}
    try:
        traci.trafficlight.setRedYellowGreenState("1", "".join(ch[vis[0][g]] for g in groups))
        for n in range(1, N + 1):
            traci.simulationStep()
            t = n * DT
            for p in ports:
                k = sum(1 for d in traci.inductionloop.getVehicleData(f"det_{p}") if d[2] > t - DT - 1e-9)
                fe[p] += [n] * k
            traci.trafficlight.setRedYellowGreenState("1", "".join(ch[vis[n - 1][g]] for g in groups))
    finally:
        traci.close()
    return fe


def self_test():
    assert match([10, 20, 100], [12, 18, 60, 101]) == [-2, 2, -1]
    assert match([], [1]) == [] and match([5], [50]) == []
    # a spurious early SUMO event is skipped, not paired with the next VISSIM one
    assert match([1, 100], [100]) == [0]
    m, r = stats([-2, 2, 4])
    assert m == 2 and abs(r - math.sqrt(8)) < 1e-12
    print("self-test ok")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--seeds", type=int, nargs="*", default=[1, 2, 3])
    ap.add_argument("--sumo", default=os.path.join(SR, "sumo.exe"))
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    os.makedirs(SCR, exist_ok=True)
    loops = read_loops(os.path.join(SR, "add01.xml"))
    ports = sorted(loops)
    lens = lane_lengths(os.path.join(SR, "sig_stop.net.xml"))
    vfe = {s: vissim_fe(s) for s in a.seeds}
    diffs = {p: {o: [] for o in OFFSETS} for p in ports}
    for o in OFFSETS:
        add = os.path.join(SCR, f"add_off{o}.xml")
        write_add(add, loops, lens, {p: o for p in ports})
        for s in a.seeds:
            fe = open_loop(s, add, a.sumo, ports)
            for p in ports:
                diffs[p][o] += match(fe[p], vfe[s].get(p, []))
        print(f"offset {o} m done", flush=True)
    best = {}
    for p in ports:
        st = {o: stats(diffs[p][o]) for o in OFFSETS}
        best[p] = min((o for o in OFFSETS if not math.isnan(st[o][1])), key=lambda o: st[o][1], default=0)  # no match within 3 s at any offset -> keep 0
        print(f"port {p}: best offset {best[p]} m, rms {st[best[p]][1]:.2f} (at 0 m: {st[0][1]:.2f}) "
              f"median {st[best[p]][0]:.1f} (at 0 m: {st[0][0]:.1f}) ticks")
    # closed loop on a scratch copy of SR with the shifted loops
    for f in os.listdir(SR):
        if f in ("sig_stop.net.xml",) or re.fullmatch(r"replay_s\d+_stop\.rou\.xml", f):
            shutil.copy(os.path.join(SR, f), os.path.join(SCR, f))
    write_add(os.path.join(SCR, "add01.xml"), loops, lens, best)
    orig = vcl.SR
    vcl.SR = SCR
    rs = vcl.load_rs()
    eq = []
    try:
        for s in a.seeds:
            sim, _, _ = vcl.run_seed(s, rs, "py", a.sumo)
            eq.append(100 * vcl.equality(sim, vcl.vissim_states(s)))
    finally:
        vcl.SR = orig
    print("closed loop SG equal: " + "/".join(f"{x:.1f}" for x in eq) + f" % (mean {sum(eq) / len(eq):.1f}, baseline 36.4/22.4/56.1)")


if __name__ == "__main__":
    main()
