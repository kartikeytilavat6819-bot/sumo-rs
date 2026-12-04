"""Vehicles entered per input link: VISSIM nosig oracle (3 seeds) vs SUMO calibration-6 Poisson protocol (10 seeds).
Window 30.1-330 s on the actual entry time. VISSIM: first sample per stable id (seed, veh_no, entry_time) of
nosig_seed{1,2,3}_traj.csv, counted by entry_link. SUMO: build_scenario.py net/routes (flows end=330, written to a
scratch dir, shared files untouched), -b 0 -e 330 --step-length 0.1, --tripinfo-output (+write-unfinished) -> depart
and departDelay (= depart actual - scheduled) per flow_<link> vehicle.
  python entry_count_check.py              # table + verdict
  python entry_count_check.py --self-test  # counting on a tiny hand-made CSV / tripinfo
"""
import csv, os, statistics as st, subprocess, sys, tempfile, xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

OC = os.path.join(os.environ.get("TEMP", tempfile.gettempdir()), "opencode")
REF = os.path.join(OC, "vissim_ref")
SUMO = os.environ.get("SUMO_BIN", r"C:\Users\karti\sumo-rs-target\debug\sumo.exe")  # set SUMO_BIN to a snapshot copy
T0, T1 = 30.1, 330.0
HERE = os.path.dirname(os.path.abspath(__file__))


def count_vissim(lines, seed):
    """{entry_link: n} of non-bus vehicles (stable id) whose entry_time is in the window; lines = CSV text lines."""
    seen, c = set(), {}
    for r in csv.DictReader(lines):
        if r["veh_type"] == "300": continue  # PT (bus) vehicles are not input-flow vehicles
        k = (seed, r["veh_no"], r["entry_time"])
        if k in seen: continue
        seen.add(k)
        if T0 <= float(r["entry_time"]) <= T1:
            c[r["entry_link"]] = c.get(r["entry_link"], 0) + 1
    return c


def count_sumo(path):
    """({link: n}, {link: [departDelay]}) of flow_<link> vehicles with actual depart in the window."""
    n, dl = {}, {}
    for t in ET.parse(path).getroot().iter("tripinfo"):
        vid = t.get("id")
        if not vid.startswith("flow_") or not T0 <= float(t.get("depart")) <= T1: continue
        link = vid[5:].split(".")[0]
        n[link] = n.get(link, 0) + 1
        dl.setdefault(link, []).append(float(t.get("departDelay")))
    return n, dl


def sd(x):
    return st.stdev(x) if len(x) > 1 else 0.0


def self_test():
    txt = ("seed,t,veh_no,entry_time,entry_link,veh_type\n1,30.1,1,5.5,23,100\n1,30.2,1,5.5,23,100\n"  # entered before window
           "1,31.0,2,31.0,23,100\n1,31.1,2,31.0,23,100\n1,40.0,3,40.0,5,100\n1,50.0,9,50.0,5,300\n"  # bus ignored
           "1,331.0,4,330.5,5,100\n")  # entered after window
    assert count_vissim(txt.splitlines(), 1) == {"23": 1, "5": 1}
    x = ('<tripinfos><tripinfo id="flow_5.0" depart="31.0" departDelay="0.5"/><tripinfo id="flow_5.1" depart="32.0" departDelay="1.5"/>'
         '<tripinfo id="flow_5.2" depart="10.0" departDelay="9"/><tripinfo id="pt_1_1" depart="40.0" departDelay="0"/></tripinfos>')
    with tempfile.TemporaryDirectory() as d:
        p = os.path.join(d, "t.xml"); open(p, "w").write(x)
        assert count_sumo(p) == ({"5": 2}, {"5": [0.5, 1.5]})
    print("self-test ok")


def one_seed(seed, rou, net, d):
    tp = os.path.join(d, f"trip_s{seed}.xml")
    subprocess.run([SUMO, "-n", net, "-r", rou, "-b", "0", "-e", "330", "--step-length", "0.1", "--seed", str(seed),
                    "--tripinfo-output", tp, "--tripinfo-output.write-unfinished", "--no-step-log",
                    "--collision.action", "warn"], capture_output=True, text=True)
    return count_sumo(tp)


def main():
    sys.path.insert(0, HERE)
    import build_scenario as B
    d = os.path.join(OC, "entry_count"); os.makedirs(d, exist_ok=True)
    net = B.NET  # read-only; the builder's routes go to the scratch dir
    B.OUTDIR = d
    sys.argv = ["build_scenario.py"]
    B.main()
    rou = os.path.join(d, "Project1.rou.xml")
    txt = open(rou, encoding="utf-8").read()
    assert txt.count('end="330"') == 4, "builder flows must end at the 330 s run window"
    vis = []
    for s in (1, 2, 3):
        with open(os.path.join(REF, f"nosig_seed{s}_traj.csv"), encoding="utf-8") as f:
            vis.append(count_vissim(f, s))
    with ThreadPoolExecutor(4) as ex:
        sim = list(ex.map(lambda s: one_seed(s, rou, net, d), range(1, 11)))
    links = sorted(set().union(*vis, *(n for n, _ in sim)), key=lambda l: int(l))
    print(f"vehicles entered in {T0}-{T1} s per input link (VISSIM 3 seeds, SUMO 10 seeds)")
    print("link  VISSIM mean+-sd   SUMO mean+-sd     diff   flag   SUMO insertion delay [s]")
    flagged = []
    for l in links:
        v = [c.get(l, 0) for c in vis]; s = [n.get(l, 0) for n, _ in sim]
        dl = [x for _, m in sim for x in m.get(l, [])]
        diff = st.mean(s) - st.mean(v)
        flag = abs(diff) > sd(v)
        if flag: flagged.append((l, diff))
        print(f"{l:>4}  {st.mean(v):7.1f} +-{sd(v):5.1f}  {st.mean(s):7.1f} +-{sd(s):5.1f}  {diff:+7.1f}  {'FLAG' if flag else '-':>4}   "
              f"{st.mean(dl) if dl else float('nan'):.3f} (max {max(dl, default=0):.1f}, n={len(dl)})")
    if not flagged:
        print("no link flagged (|diff| <= 1 sd of VISSIM)")
    for l, diff in flagged:
        if diff > 0:
            print(f"link {l}: SUMO enters MORE than VISSIM -> lower the flow rate (period=exp(vol/3600)) or add VISSIM's entry hold-back "
                  "(departSpeed/departLane in flow_%s of build_scenario.py)" % l)
        else:
            print(f"link {l}: SUMO enters FEWER than VISSIM -> check insertion delay (full entry lane): change departLane "
                  "(\"best\" -> \"free\"/\"random\"), departSpeed or flow end in flow_%s of build_scenario.py" % l)


if __name__ == "__main__":
    self_test() if "--self-test" in sys.argv else main()
