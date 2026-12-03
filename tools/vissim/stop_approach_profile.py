"""How vehicles slow into a stop: VISSIM vs signals-on SUMO replay (STATUS.md 3: links 17/18, stop counts 1.29x VISSIM).

Approach = a vehicle that goes from > 5 m/s to < 0.5 m/s within 150 m (path length, integral of v dt) of the stop sample.
Per approach, with samples every 0.1 s and window t >= 30.1 s (as queue_start_check.py):
  stop sample  j = first sample with v < 0.5 after the peak
  cruise       = max speed in the 150 m before j (must be > 5 m/s); peak = its last sample
  brake start  = first sample after the peak with v < cruise - 1 m/s; brake distance = path length from there to j
  mean decel   = (v_brake_start - v_j) / (t_j - t_brake_start)
  stop gap     = leader_pos - own_pos at j (same lane, nearest car ahead that is also < 0.5 m/s there, <= 30 m), if any
Buses (veh_type 300 / pt_*) are dropped by the loaders of queue_start_check.py, which this reuses.
SUMO side: replay of replay_s{N}_stop.rou.xml on sig_stop.net.xml with the existing sumo.exe (run once, FCD cached).
PASS if p50 brake distance and p50 decel are each within 25 % of VISSIM; otherwise the S/V ratios are printed.

  python tools/vissim/stop_approach_profile.py [--seeds 1 2 3] [--rerun]
  python tools/vissim/stop_approach_profile.py --self-test
"""
import argparse, os, subprocess, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import queue_start_check as Q

V_HI, V_STOP, WIN, DROP, GAPMAX, TMIN = 5.0, 0.5, 150.0, 1.0, 30.0, 301


def pct(x, q):
    x = sorted(x)
    if not x:
        return float("nan")
    k = (len(x) - 1) * q
    f = int(k)
    return x[f] + (x[min(f + 1, len(x) - 1)] - x[f]) * (k - f)


def approaches(tr, tmin=TMIN):
    """[(brake_dist_m, mean_decel, stop_gap_m or None)] for every approach in tr (vid -> [(tick, lane, pos, v)])."""
    at = {}  # (tick, lane) -> [(pos, v)] for the leader lookup
    for rows in tr.values():
        for t, lane, pos, v in rows:
            at.setdefault((t, lane), []).append((pos, v))
    out = []
    for rows in tr.values():
        rows = sorted(rows)
        n = len(rows)
        d = [0.0] * n  # path length at each sample (trapezoid); breaks in the series count as 0.1 s steps
        for i in range(1, n):
            dt = (rows[i][0] - rows[i - 1][0]) / 10.0
            d[i] = d[i - 1] + 0.5 * (rows[i][3] + rows[i - 1][3]) * dt
        i = 1
        while i < n:
            if not (rows[i][3] < V_STOP <= rows[i - 1][3] and rows[i][0] >= tmin):
                i += 1
                continue
            j = i
            k = j
            while k > 0 and d[j] - d[k - 1] <= WIN and rows[k - 1][0] == rows[k][0] - 1:
                k -= 1
            win = range(k, j)
            peak = max(win, key=lambda m: (rows[m][3], m))
            cruise = rows[peak][3]
            if cruise > V_HI:
                b = next((m for m in range(peak, j) if rows[m][3] < cruise - DROP), None)
                if b is not None:
                    t, lane, pos, _ = rows[j]
                    ahead = [p for p, v in at.get((t, lane), []) if p > pos + 1e-9 and v < V_STOP and p - pos <= GAPMAX]
                    out.append((d[j] - d[b], (rows[b][3] - rows[j][3]) / ((rows[j][0] - rows[b][0]) / 10.0),
                                min(ahead) - pos if ahead else None))
            while i < n and rows[i][3] < V_STOP:  # next approach only after the vehicle has moved again
                i += 1
            i += 1
    return out


def sumo_fcd(seed, exe, rerun):
    out = f"{Q.SIG}/spf/fcd_s{seed}.xml"
    if rerun or not os.path.exists(out):
        os.makedirs(f"{Q.SIG}/spf", exist_ok=True)
        for f in ("det01.xml", "tls.xml"):
            if os.path.exists(f"{Q.SIG}/{f}"):
                os.remove(f"{Q.SIG}/{f}")
        with open(f"{Q.SIG}/spf/log{seed}.txt", "w") as lg:
            subprocess.run([exe, "-n", "sig_stop.net.xml", "-r", f"replay_s{seed}_stop.rou.xml", "-a", "add01.xml",
                            "--step-length", "0.1", "--end", "330.1", "--seed", str(seed), "--no-step-log", "true",
                            "--fcd-output", out], cwd=Q.SIG, stdout=lg, stderr=subprocess.STDOUT, check=True)
        for f in ("det01.xml", "tls.xml"):  # the add file writes these next to the net; park them
            if os.path.exists(f"{Q.SIG}/{f}"):
                os.replace(f"{Q.SIG}/{f}", f"{Q.SIG}/spf/{f[:-4]}_s{seed}.xml")
    return out


def self_test():
    # Car cruises 10 m/s, brakes at 2 m/s2 from t=32.0 s (50 m of braking), stops at 37.0 s; a stopped leader is 8 m ahead.
    p = os.path.join(tempfile.mkdtemp(), "fcd.xml")
    x0, tb = 100.0, 32.0
    out = ["<fcd-export>"]
    for ti in range(300, 400):
        t = ti / 10
        dt = t - tb
        v = 10.0 if dt <= 0 else max(0.0, 10.0 - 2.0 * dt)
        x = x0 + (10.0 * t if dt <= 0 else 10.0 * tb + 10.0 * dt - dt * dt)
        xs = min(x, x0 + 10.0 * tb + 25.0)
        out.append(f'<timestep time="{t:.1f}"><vehicle id="a" lane="1_0" pos="{xs:.3f}" speed="{v:.3f}"/>'
                   f'<vehicle id="b" lane="1_0" pos="{x0 + 10.0 * tb + 25.0 + 8.0:.3f}" speed="0"/></timestep>')
    out.append("</fcd-export>")
    open(p, "w").write("\n".join(out))
    r = approaches(Q.load_sumo(p), tmin=0)
    assert len(r) == 1, r
    dist, dec, gap = r[0]
    # brake start = first sample < 9 m/s = 8.8 m/s: 8.8^2/(2*2) = 19.36 m left; decel 2 m/s2; gap 8 m (+0.04 m: stop sample is at 0.4 m/s)
    assert abs(dist - 19.36) < 0.1 and abs(dec - 2.0) < 0.05 and abs(gap - 8.0) < 0.1, r
    assert pct([1, 2, 3, 4], 0.5) == 2.5
    print("self-test ok")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--seeds", type=int, nargs="+", default=[1, 2, 3])
    ap.add_argument("--sumo", default=f"{Q.SIG}/sumo.exe")
    ap.add_argument("--rerun", action="store_true", help="re-run SUMO even if the cached FCD exists")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    res = {"V": [], "S": []}
    for s in a.seeds:
        res["V"] += approaches(Q.load_vissim(s))
        res["S"] += approaches(Q.load_sumo(sumo_fcd(s, a.sumo, a.rerun)))
    st = {}
    for k, r in res.items():
        g = [x[2] for x in r if x[2] is not None]
        st[k] = (len(r), pct([x[0] for x in r], .5), pct([x[0] for x in r], .9), pct([x[1] for x in r], .5),
                 pct([x[1] for x in r], .9), pct(g, .5), len(g))
    V, S = st["V"], st["S"]
    print(f"approaches V/S {V[0]}/{S[0]}")
    print(f"brake start distance p50/p90 V/S m {V[1]:.1f}/{V[2]:.1f} {S[1]:.1f}/{S[2]:.1f}")
    print(f"mean decel p50/p90 V/S m/s^2 {V[3]:.2f}/{V[4]:.2f} {S[3]:.2f}/{S[4]:.2f}")
    print(f"stop gap p50 V/S m {V[5]:.2f}/{S[5]:.2f} (n with leader {V[6]}/{S[6]})")
    rd, ra = S[1] / V[1], S[3] / V[3]
    if abs(rd - 1) <= .25 and abs(ra - 1) <= .25:
        print("PASS p50 brake distance and p50 decel each within 25 % of VISSIM")
    else:
        print(f"FAIL p50 brake distance S/V = {rd:.2f}, p50 decel S/V = {ra:.2f} (each must be within 0.75-1.25)")


if __name__ == "__main__":
    main()
