"""Standing-spacing sweep on the signals-on replay (STATUS.md 3/4). Scratch harness: %TEMP%/opencode/sig_replay.
Usage: python standing_gap_sweep.py            (runs every variant, seeds 1-3, prints a markdown table)
Per variant: standing spacing (cars < 0.1 m/s, same edge, consecutive, front-to-front < 15 m), median green discharge
headway at the 8 stop lines (consecutive crossings < 6 s apart), pooled served ratio SUMO/VISSIM, collision warnings."""
import json, os, re, statistics as st, subprocess, sys
SR = os.path.join(os.environ["TEMP"], "opencode", "sig_replay")
# (tag, extra vType attributes, W74 param overrides) -- values from Project1.inpx (drivingBehavior 1: w74ax 2, bxAdd 2,
# bxMult 3; vehicle type 100 car mean length 4.483 m; W74 has no minGap)
V = [
    ("base",  '', {}),                                          # replay default: length 5, minGap 2.5
    ("mg0",   'minGap="0"', {}),                                # reported earlier (junction_spillback.md)
    ("inpx",  'minGap="0" length="4.483"', {}),                 # earlier "mg0l"; ax=2 -> L+ax = 6.48 m
    ("ax15",  'minGap="0" length="4.483"', {"w74ax": 1.5}),     # ax below the .inpx value: bounds the parameter
    ("ax10",  'minGap="0" length="4.483"', {"w74ax": 1.0}),
    ("ax05",  'minGap="0" length="4.483"', {"w74ax": 0.5}),
    ("mg0sh",  'minGap="0" length="4.483" tau="0.5"', {}),      # tau only feeds secure gap / Krauss paths
    ("full",  'minGap="0" length="4.483"', {"vissimW74FullModel": "true"}),
]
def run(tag, vtx, ps):
    env = dict(os.environ, XTAG="_" + tag, VTX=vtx, NETF="sig_stop.net.xml", PSUB=json.dumps(ps))
    subprocess.run([sys.executable, "replay_sw2.py", "1", "2", "3"], cwd=SR, env=env, check=True, capture_output=True)
def measure(tag):
    code = r'''
import os, re, statistics as st, xml.etree.ElementTree as ET, link_metrics_sp as L, link_diag_sp as D
sp=[]
for s in (1,2,3):
    last={}
    for ev,e in ET.iterparse(f"{L.OUT}/fcd_s{s}{L.TAG}.xml",events=("end",)):
        if e.tag!="timestep": continue
        if float(e.get("time"))<30.1: e.clear(); continue
        lane={}
        for v in e.iter("vehicle"):
            if v.get("id").startswith("pt_") or float(v.get("speed"))>=0.1: continue
            lane.setdefault(v.get("lane"),[]).append(float(v.get("pos")))
        for ln,ps in lane.items():
            ps.sort(reverse=True)
            sp += [a-b for a,b in zip(ps,ps[1:]) if a-b<15]
        e.clear()
hw=[]; tv=ts=0
for s in (1,2,3):
    for g,e in L.SG_EDGE.items():
        cr=D.cross_and_feed(L.sumo_traj(s),e)[0]; hw+=[b-a for a,b in zip(cr,cr[1:]) if b-a<6]
        tv+=L.metrics(L.vissim_traj(s),L.onsets(s,"V"))[g]["served"]; ts+=L.metrics(L.sumo_traj(s),L.onsets(s,"S"))[g]["served"]
col=sum(len(re.findall("ollision",open(f"{L.OUT}/sumo_s{s}{L.TAG}.log").read())) for s in (1,2,3))
print(f"{st.mean(sp):.2f}|{len(sp)}|{st.median(hw):.2f}|{len(hw)}|{ts}/{tv}|{ts/tv:.3f}|{col}")
'''
    env = dict(os.environ, XTAG="_" + tag, NETF="sig_stop.net.xml")
    return subprocess.run([sys.executable, "-c", code], cwd=SR, env=env, check=True, capture_output=True, text=True).stdout.strip()
if __name__ == "__main__":
    only = sys.argv[1:]
    import collections, csv  # VISSIM reference row, same definitions (traj pos ft, speed mph, t >= 30.1)
    sp, hw = [], []
    for s in (1, 2, 3):
        by = collections.defaultdict(list)
        for r in csv.DictReader(open(os.path.join(os.environ["TEMP"], "opencode", "vissim_ref", f"sigon_seed{s}_traj.csv"))):
            if r["veh_type"] != "300" and float(r["t"]) >= 30.1 and float(r["speed"]) * 0.44704 < 0.1 and int(r["link"]) < 10000:
                by[(r["t"], r["link"])].append(float(r["pos"]) * 0.3048)
        for ps in by.values():
            ps.sort(reverse=True); sp += [a - b for a, b in zip(ps, ps[1:]) if a - b < 15]
    print("VISSIM reference standing spacing: %.2f m (n=%d)" % (st.mean(sp), len(sp)))
    print("| variant | vType | standing spacing m (n) | green headway s (n) | served S/V | ratio | collision warnings |\n|---|---|---|---|---|---|---|")
    for tag, vtx, ps in V:
        if only and tag not in only: continue
        run(tag, vtx, ps); a = measure(tag).split("|")
        print(f"| {tag} | {vtx} {ps or ''} | {a[0]} ({a[1]}) | {a[2]} ({a[3]}) | {a[4]} | {a[5]} | {a[6]} |", flush=True)
