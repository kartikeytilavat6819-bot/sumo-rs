"""Stop-line crossings by signal state (green / amber / red / red > 1 s after amber), VISSIM vs signals-on SUMO replay.
Follow-up to sigon_link_speed.md (220 vs 354 served, 0.62x) and queue_discharge_headway.md / standing_gap_sweep.md (discharge side);
this measures the END of green: do VISSIM vehicles enter on amber where SUMO's decel-based amber rule stops them?

Inputs (scratch harness %TEMP%/opencode, same as sigon_link_speed.md; nothing is written or edited):
  vissim_ref/sigon_seed{N}_traj.csv, vissim_ref/sigon_seed{N}_sg.csv      VISSIM trajectories and signal-group states
  sig_replay/fcd_s{N}_sigfcd.xml, tls_s{N}_sigfcd.xml, sig_stop.net.xml   SUMO replay (replay_fcd.py 1 2 3) on the true-scale net
Definitions (as link_metrics.py): 8 signal links (SG -> edge), buses (veh_type 300) and pt_* dropped, window 30.1-330.1 s, 0.1 s samples,
stub length = lane length in sig_stop.net.xml. Crossing = first sample after the vehicle was on the link (pos <= stub length) that is not
on the link at pos <= stub length; its tick is the crossing time. Speed at crossing = speed of the last on-link sample (m/s -> mph).
State = state of the SG serving the link at the crossing tick (VISSIM sg.csv events; SUMO tls state char of that SG via vissim.linkGroups,
G/g green, y amber, r/u red). Classes: green | amber | red (<= 1 s after amber ended, or no amber seen) | red>1s (> 1 s after amber ended).
Cycle = [green onset, next green onset) of the SG; "last crossing" = latest crossing in the cycle; its time-since-amber-onset is
t_cross - first amber onset in that cycle (negative = it crossed in green before amber). Cycles without a crossing or without amber skipped.
PASS if pooled amber-count ratio SUMO/VISSIM is within 0.75-1.25; otherwise the ratio and the amber length (s) of both sides are printed.

Repro:  python tools/vissim/sigon_amber_crossings.py            (needs %TEMP%/opencode/{vissim_ref,sig_replay} as above)
        python tools/vissim/sigon_amber_crossings.py --self-test
"""
import csv, os, re, statistics as st, sys
import xml.etree.ElementTree as ET

T = os.environ.get("TEMP", "/tmp")
OUT = os.path.join(T, "opencode", "sig_replay"); REF = os.path.join(T, "opencode", "vissim_ref")
FT, MPH = 0.3048, 0.44704; T0, T1 = 30.1, 330.1
SG_EDGE = {1: "19", 2: "2", 3: "15", 4: "17", 5: "3", 6: "18", 7: "20", 8: "16"}
NAME = {1: "WBL", 2: "EBT", 3: "SBL", 4: "NBT", 5: "EBL", 6: "WBT", 7: "NBL", 8: "SBT"}
CLASSES = ("green", "amber", "red", "red>1s")
SEEDS = (1, 2, 3)

def classify(state, since_amber_end):
    """state in GREEN/AMBER/RED; since_amber_end = s since the SG left amber (None if it never was amber before)."""
    if state == "GREEN": return "green"
    if state == "AMBER": return "amber"
    return "red>1s" if since_amber_end is not None and since_amber_end > 1.0 + 1e-9 else "red"

class SG:
    """Per-tick state track of one SG: seq[n] for tick n (0.1 s) -> 'GREEN'/'AMBER'/'RED'."""
    def __init__(self, seq): self.seq = seq
    def state(self, n): return self.seq[min(max(n, 0), len(self.seq) - 1)]
    def since_amber_end(self, n):  # s since the last AMBER tick ended, if the SG is RED at n and amber preceded this red run
        if self.state(n) != "RED": return None
        k = n
        while k > 0 and self.seq[k] == "RED": k -= 1
        return (n - k - 1) / 10.0 + 0.1 if self.seq[k] == "AMBER" else None  # k = last amber tick; red onset = k+1
    def green_onsets(self): return [n for n in range(1, len(self.seq)) if self.seq[n] == "GREEN" and self.seq[n - 1] != "GREEN"]
    def amber_onsets(self): return [n for n in range(1, len(self.seq)) if self.seq[n] == "AMBER" and self.seq[n - 1] != "AMBER"]
    def amber_len(self):
        runs, c = [], 0
        for s in self.seq:
            if s == "AMBER": c += 1
            elif c: runs.append(c / 10.0); c = 0
        return st.mean(runs) if runs else float("nan")

def vissim_sg(seed, nticks=3301):
    ev = sorted((round(float(r["t"]) * 10), int(r["sg"]), r["state"].upper()) for r in csv.DictReader(open(os.path.join(REF, "sigon_seed%d_sg.csv" % seed))))
    cur, i, seqs = {}, 0, {g: [] for g in SG_EDGE}
    for n in range(nticks):
        while i < len(ev) and ev[i][0] <= n: cur[ev[i][1]] = ev[i][2]; i += 1
        for g in SG_EDGE: seqs[g].append(cur.get(g, "RED"))
    return {g: SG(s) for g, s in seqs.items()}

def sumo_sg(seed):
    net = open(os.path.join(OUT, "sig_stop.net.xml")).read()
    groups = [int(x) for x in re.search(r'key="vissim.linkGroups" value="([^"]*)"', net).group(1).split()]
    rows = re.findall(r'<tlsState time="([\d.]+)" id="1" programID="[^"]*" phase="\d+" state="([^"]*)"', open(os.path.join(OUT, "tls_s%d_sigfcd.xml" % seed)).read())
    by = {round(float(t) * 10): s for t, s in rows}
    cm = {"G": "GREEN", "g": "GREEN", "y": "AMBER"}
    seqs = {g: [] for g in SG_EDGE}
    for n in range(max(by) + 1):
        s = by.get(n, by.get(n - 1))
        if n not in by: by[n] = s
        for g in SG_EDGE: seqs[g].append(cm.get(s[groups.index(g)], "RED"))
    return {g: SG(s) for g, s in seqs.items()}

def stub_lengths():
    net = open(os.path.join(OUT, "sig_stop.net.xml")).read()
    return {e: float(re.search(r'<lane id="%s_0"[^>]*length="([\d.]+)"' % e, net).group(1)) for e in SG_EDGE.values()}

def vissim_traj(seed):  # veh -> [(tick, link, pos_m, v_mps)]
    tr = {}
    for r in csv.DictReader(open(os.path.join(REF, "sigon_seed%d_traj.csv" % seed))):
        if r["veh_type"] == "300": continue
        tr.setdefault((r["veh_no"], r["entry_time"]), []).append((round(float(r["t"]) * 10), r["link"], float(r["pos"]) * FT, float(r["speed"]) * MPH))
    return tr

def sumo_traj(seed):
    tr = {}
    for ev, e in ET.iterparse(os.path.join(OUT, "fcd_s%d_sigfcd.xml" % seed), events=("end",)):
        if e.tag == "timestep":
            t = round(float(e.get("time")) * 10)
            for v in e.iter("vehicle"):
                if v.get("id").startswith("pt_"): continue
                tr.setdefault(v.get("id"), []).append((t, v.get("lane").rsplit("_", 1)[0], float(v.get("pos")), float(v.get("speed"))))
            e.clear()
    return tr

def crossings(tr, edge, head):
    """[(tick, speed_mps_of_last_on_link_sample)] stop-line crossings inside the window (rule in the docstring)."""
    out = []
    for rows in tr.values():
        rows = sorted(rows); seen, last_v = False, 0.0
        for t, l, p, v in rows:
            if l == edge and p <= head + 1e-6: seen, last_v = True, v
            elif seen:
                if T0 * 10 <= t <= T1 * 10: out.append((t, last_v))
                break
    return sorted(out)

def link_stats(cross, sg):
    cnt = dict.fromkeys(CLASSES, 0); amber_v = []
    for t, v in cross:
        c = classify(sg.state(t), sg.since_amber_end(t)); cnt[c] += 1
        if c == "amber": amber_v.append(v / MPH)
    gons = [n for n in sg.green_onsets()] + [10 ** 9]; aons = sg.amber_onsets(); last = []
    for a, b in zip(gons, gons[1:]):
        cr = [t for t, _ in cross if a <= t < b]; am = [n for n in aons if a <= n < b]
        if cr and am: last.append((max(cr) - am[0]) / 10.0)
    return dict(cnt=cnt, amber_v=amber_v, last=last, n=len(cross))

def pooled(stats):
    cnt = {c: sum(s["cnt"][c] for s in stats) for c in CLASSES}
    return dict(cnt=cnt, amber_v=[v for s in stats for v in s["amber_v"]], last=[x for s in stats for x in s["last"]], n=sum(s["n"] for s in stats))

def fmt(s):
    m = lambda a: "%.2f" % st.mean(a) if a else "-"
    return "%4d %5d %5d %6d | %6s %7s" % (s["cnt"]["green"], s["cnt"]["amber"], s["cnt"]["red"], s["cnt"]["red>1s"], m(s["amber_v"]), m(s["last"]))

def ratio_verdict(amb_s, amb_v, len_s, len_v):
    r = amb_s / amb_v if amb_v else float("inf")
    if 0.75 <= r <= 1.25: return "PASS: amber crossings SUMO/VISSIM = %.2f (within 0.75-1.25)" % r
    return "FAIL: amber crossings SUMO/VISSIM = %.2f (outside 0.75-1.25); amber length used: VISSIM %.2f s, SUMO %.2f s" % (r, len_v, len_s)

def self_test():
    seq = ["RED"] * 5 + ["GREEN"] * 20 + ["AMBER"] * 35 + ["RED"] * 40  # green 5-24, amber 25-59, red 60-99 (ticks)
    sg = SG(seq)
    assert sg.green_onsets() == [5] and sg.amber_onsets() == [25] and abs(sg.amber_len() - 3.5) < 1e-12
    cases = [(10, "green"), (40, "amber"), (65, "red"), (80, "red>1s")]  # 4 hand-made crossing ticks
    got = [(n, classify(sg.state(n), sg.since_amber_end(n))) for n, _ in cases]
    assert got == cases, got
    assert sg.since_amber_end(61) is not None and abs(sg.since_amber_end(61) - 0.2) < 1e-9
    s = link_stats([(10, 4.0), (40, 8.9408), (65, 1.0), (80, 0.0)], sg)
    assert s["cnt"] == {"green": 1, "amber": 1, "red": 1, "red>1s": 1} and abs(s["amber_v"][0] - 20.0) < 1e-9
    assert s["last"] == [(80 - 25) / 10.0]
    assert ratio_verdict(10, 10, 3.5, 3.5).startswith("PASS") and ratio_verdict(5, 10, 3.0, 3.5).startswith("FAIL")
    print("self-test ok")

def main():
    heads = stub_lengths(); per = {"V": {}, "S": {}}; lens = {"V": [], "S": []}
    for seed in SEEDS:
        for k, trf, sgf in (("V", vissim_traj, vissim_sg), ("S", sumo_traj, sumo_sg)):
            tr, sgs = trf(seed), sgf(seed)
            for g, e in SG_EDGE.items():
                per[k].setdefault(g, []).append(link_stats(crossings(tr, e, heads[e]), sgs[g]))
                lens[k].append(sgs[g].amber_len())
    print("%-8s | %-34s | %-34s" % ("", "VISSIM", "SUMO"))
    hdr = "%4s %5s %5s %6s | %6s %7s" % ("grn", "amb", "red", "red>1s", "ambMph", "lastAmb")
    print("%-8s | %s | %s" % ("link", hdr, hdr))
    for g, e in SG_EDGE.items():
        print("%-8s | %s | %s" % ("%s %s" % (e, NAME[g]), fmt(pooled(per["V"][g])), fmt(pooled(per["S"][g]))))
    pv, ps = pooled([s for g in SG_EDGE for s in per["V"][g]]), pooled([s for g in SG_EDGE for s in per["S"][g]])
    print("%-8s | %s | %s" % ("pooled", fmt(pv), fmt(ps)))
    print("(ambMph = mean speed of amber crossings; lastAmb = mean s from amber onset to last crossing of the cycle; seeds %s)" % (SEEDS,))
    lv = st.mean([x for x in lens["V"] if x == x]); ls = st.mean([x for x in lens["S"] if x == x])
    print(ratio_verdict(ps["cnt"]["amber"], pv["cnt"]["amber"], ls, lv))

if __name__ == "__main__":
    if "--self-test" in sys.argv: self_test(); sys.exit()
    main()
