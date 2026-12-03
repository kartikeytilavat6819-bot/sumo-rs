"""One-at-a-time vType sweep on the signals-on replay: which of tau/accel/sigma/startupDelay closes the discharge gap?
(STATUS.md 3/4: SUMO serves 220 vs VISSIM 354; green discharge headway 4.4-5.4 s vs 2.1-2.8 s.)
Reuses the replay of standing_gap_sweep.run (replay_sw2.py: sig_stop.net.xml, VISSIM departures, 0.1 s, seeds 1-3, buses excluded)
and the served/crossing code of link_metrics_sp / link_diag_sp (t 30.1-330.1). Scratch harness %TEMP%/opencode/sig_replay.
Headway = MEAN gap between consecutive stop-line crossings on the same edge that are < 8 s apart (the 8 SG edges, seeds 1-3);
shortcut: not restricted to "inside the SG's green" as in queue_discharge_headway.md (needs the tls trace), <8 s gap already drops red gaps.
VISSIM reference: served 354 (8 links x 3 seeds), headway 2.1-2.8 s (target = 2.45 s +-25 %: PASS needs served ratio >= 0.9 too).
Repro:   python sigon_discharge_sweep.py [--only SUBSTR ...]     |     python sigon_discharge_sweep.py --self-test
Each variant changes ONE vType attribute from the replay default (base row); tags _ds_*.
RESULTS (run 2026-12-02):
| variant | vType attrs | served S/V (ratio) | mean green headway s |
|---|---|---|---|
| base |  | 220/354 (0.621) | 4.34 |
| tau0.5 | tau="0.5" | 220/354 (0.621) | 4.35 |
| tau0.8 | tau="0.8" | 220/354 (0.621) | 4.34 |
| tau1 | tau="1" | 220/354 (0.621) | 4.34 |
| tau1.2 | tau="1.2" | 220/354 (0.621) | 4.33 |
| acc2 | accel="2" | 204/354 (0.576) | 4.76 |
| acc3.5 | accel="3.5" | 264/354 (0.746) | 3.79 |
| acc26 | accel="2.6" | 220/354 (0.621) | 4.34 |
| sig0 | sigma="0" | 220/354 (0.621) | 4.34 |
| sig0.5 | sigma="0.5" | 220/354 (0.621) | 4.34 |
| sud05 | startupDelay="0.5" | 218/354 (0.616) | 4.28 |
| sud0 | startupDelay="0" | 220/354 (0.621) | 4.34 |
BEST: acc3.5 [accel="3.5"] served=264 (0.746x) headway=3.79
FAIL"""
import os, statistics as st, subprocess, sys
import standing_gap_sweep as sgs

SR, V_SERVED, HW_LO, HW_HI = sgs.SR, 354, 2.1, 2.8
HW_REF = (HW_LO + HW_HI) / 2

def headway(crossings, gap=8.0):  # crossings: per-lane/edge sorted times; mean of consecutive gaps < gap
    g = [b - a for cr in crossings for a, b in zip(cr, cr[1:]) if b - a < gap]
    return st.mean(g) if g else float("nan")

def verdict(served, hw):
    return "PASS" if served / V_SERVED >= 0.9 and abs(hw - HW_REF) <= 0.25 * HW_REF else "FAIL"

def variants():
    yield "base", ""
    for t in (0.5, 0.8, 1.0, 1.2): yield "tau%g" % t, 'tau="%g"' % t
    for a in (2.0, 3.5): yield "acc%g" % a, 'accel="%g"' % a  # 2.6 is the default (= base)
    yield "acc26", 'accel="2.6"'
    for s in (0, 0.5): yield "sig%g" % s, 'sigma="%g"' % s
    yield "sud05", 'startupDelay="0.5"'; yield "sud0", 'startupDelay="0"'

MEAS = r'''
import json, link_metrics_sp as L, link_diag_sp as D
cr=[]; ts=0
for s in (1,2,3):
    for g,e in L.SG_EDGE.items():
        cr.append(D.cross_and_feed(L.sumo_traj(s),e)[0]); ts+=L.metrics(L.sumo_traj(s),L.onsets(s,"S"))[g]["served"]
print(json.dumps([ts,cr]))
'''

def measure(tag):
    import json
    env = dict(os.environ, XTAG="_ds_" + tag, NETF="sig_stop.net.xml")
    ts, cr = json.loads(subprocess.run([sys.executable, "-c", MEAS], cwd=SR, env=env, check=True, capture_output=True, text=True).stdout)
    return ts, headway(cr)

def self_test():  # the assert above documents the rule; recompute with explicit numbers
    assert abs(headway([[0, 2, 4, 10, 12]]) - 3.0) < 1e-12      # gaps 2,2,6,2 all < 8
    assert abs(headway([[0, 2], [0, 3, 20]]) - 2.5) < 1e-12     # gap 17 dropped; 2 and 3 kept
    assert headway([[0, 20]]) != headway([[0, 20]])             # empty -> nan
    assert verdict(354, 2.45) == "PASS" and verdict(300, 2.45) == "FAIL" and verdict(354, 4.0) == "FAIL"
    print("self-test ok")

if __name__ == "__main__":
    if "--self-test" in sys.argv: self_test(); sys.exit()
    if "--help" in sys.argv or "-h" in sys.argv: print(__doc__); sys.exit()
    only = [a for a in sys.argv[1:] if not a.startswith("-")]
    res = []
    print("| variant | vType attrs | served S/V (ratio) | mean green headway s |\n|---|---|---|---|")
    for tag, vtx in variants():
        if only and not any(o in tag for o in only): continue
        sgs.run("ds_" + tag, vtx, {}); ts, hw = measure(tag)
        res.append((tag, vtx, ts, hw))
        print("| %s | %s | %d/%d (%.3f) | %.2f |" % (tag, vtx, ts, V_SERVED, ts / V_SERVED, hw), flush=True)
    ok = [r for r in res if r[3] == r[3]]
    tag, vtx, ts, hw = min(ok, key=lambda r: (verdict(r[2], r[3]) != "PASS", -r[2] / V_SERVED + abs(r[3] - HW_REF) / HW_REF))
    print("BEST: %s [%s] served=%d (%.3fx) headway=%.2f" % (tag, vtx, ts, ts / V_SERVED, hw))
    print(verdict(ts, hw))
