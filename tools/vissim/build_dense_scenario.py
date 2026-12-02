#!/usr/bin/env python3
"""Build a dense multi-lane weaving scenario where the W74 secure gap binds.

Project1 is single-lane and sparse, so ``get_secure_gap`` (lane changing and
insertion only) never binds there (crates/vissim_w74/analysis/project1_calibration3.md).

Network (two directions, 3 lanes each, 2 km, 50 km/h):

    W ----1500 m---- A ----500 m---- E        A--S / A--N: 1-lane side roads (200 m)

At junction A the rightmost lane (lane 0) of each 3-lane approach is a
right-turn-only lane into a 1-lane side road; lanes 1 and 2 only go straight.
Vehicles depart on a random lane (SUMO RNG, ``--seed``), so through traffic that
starts on lane 0 must move left and turning traffic that starts on lanes 1-2 must
move right. Both are mandatory (strategic) lane changes across a 1500 m weaving section.

Demand per direction at ``--demand-scale 1.0``: 3600 veh/h through + 1200 veh/h turning
= 4800 veh/h on 3 lanes (1600 veh/h/lane at entry). After the split that is 1800 veh/h/lane
on the 2 through lanes (about capacity) and 1200 veh/h on the 1 turn lane, so the
weaving section saturates. Total 9600 veh/h.

Emits <out>/dense.{nod,edg,con}.xml (netconvert input), dense.net.xml, dense.rou.xml,
dense.sumocfg and, with --ref-header, dense_ref.csv (VISSIM export header, no rows) for
compare_scenario.py. The only randomness is SUMO's own RNG, seeded via --seed.
"""

import argparse
import os
import shutil
import subprocess
import sys
import xml.etree.ElementTree as ET

DEFAULT_OUT = r"C:\Users\karti\AppData\Local\Temp\opencode\dense_scenario"
SPEED = 13.89  # m/s, 50 km/h arterial
THROUGH_VPH = 3600  # per direction, scale 1.0
TURN_VPH = 1200  # per direction, scale 1.0
VISSIM_HEADER = "t,No,Link,VehType,Lane,Pos,Speed,Acceleration\n"

NODES = [("W", 0, 0, "dead_end"), ("A", 1500, 0, "priority"), ("E", 2000, 0, "dead_end"),
         ("S", 1500, -200, "dead_end"), ("N", 1500, 200, "dead_end")]
# id, from, to, lanes
EDGES = [("WA", "W", "A", 3), ("AE", "A", "E", 3), ("EA", "E", "A", 3), ("AW", "A", "W", 3),
         ("AS", "A", "S", 1), ("AN", "A", "N", 1)]
# from, to, fromLane, toLane: lane 0 turns only, lanes 1-2 go only straight (to lanes 1-2)
CONNECTIONS = [("WA", "AS", 0, 0), ("WA", "AE", 1, 1), ("WA", "AE", 2, 2),
               ("EA", "AN", 0, 0), ("EA", "AW", 1, 1), ("EA", "AW", 2, 2)]
ROUTES = [("east_through", "WA AE", THROUGH_VPH), ("east_turn", "WA AS", TURN_VPH),
          ("west_through", "EA AW", THROUGH_VPH), ("west_turn", "EA AN", TURN_VPH)]


def write(path, text):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def plain_xml(out):
    nod = "".join('    <node id="%s" x="%d" y="%d" type="%s"/>\n' % n for n in NODES)
    edg = "".join('    <edge id="%s" from="%s" to="%s" numLanes="%d" speed="%.2f"/>\n'
                  % (e + (SPEED,)) for e in EDGES)
    con = "".join('    <connection from="%s" to="%s" fromLane="%d" toLane="%d"/>\n' % c
                  for c in CONNECTIONS)
    write(os.path.join(out, "dense.nod.xml"), "<nodes>\n%s</nodes>\n" % nod)
    write(os.path.join(out, "dense.edg.xml"), "<edges>\n%s</edges>\n" % edg)
    write(os.path.join(out, "dense.con.xml"), "<connections>\n%s</connections>\n" % con)


def run_netconvert(netconvert, out):
    cmd = [netconvert, "-n", "dense.nod.xml", "-e", "dense.edg.xml", "-x", "dense.con.xml",
           "-o", "dense.net.xml", "--no-turnarounds", "true", "--seed", "42"]
    subprocess.run(cmd, cwd=out, check=True)


def check_net(path):
    """Fail if netconvert added connections that would let vehicles skip the lane changes."""
    got = {(c.get("from"), c.get("to"), int(c.get("fromLane")), int(c.get("toLane")))
           for c in ET.parse(path).getroot().findall("connection")
           if not c.get("from").startswith(":")}
    assert got == set(CONNECTIONS), "unexpected connections: %s" % sorted(got ^ set(CONNECTIONS))


def routes_xml(scale, end):
    lines = ['<?xml version="1.0" encoding="UTF-8"?>', "<routes>",
             '    <vType id="vissimCar" carFollowModel="Wiedemann">',
             '        <param key="vissimW74" value="true"/>',
             '        <param key="w74ax" value="2.0"/>',
             '        <param key="w74bxAdd" value="2.0"/>',
             '        <param key="w74bxMult" value="3.0"/>',
             "    </vType>"]
    lines += ['    <route id="%s" edges="%s"/>' % (rid, edges) for rid, edges, _ in ROUTES]
    lines += ['    <flow id="%s" type="vissimCar" route="%s" vehsPerHour="%.2f" begin="0" end="%d" '
              'departLane="random" departSpeed="max"/>' % (rid, rid, vph * scale, end)
              for rid, _, vph in ROUTES]
    return "\n".join(lines + ["</routes>", ""])


def sumocfg_xml(seed, end):
    return ('<?xml version="1.0" encoding="UTF-8"?>\n<configuration>\n'
            '    <input>\n        <net-file value="dense.net.xml"/>\n'
            '        <route-files value="dense.rou.xml"/>\n    </input>\n'
            '    <time>\n        <begin value="0"/>\n        <end value="%d"/>\n'
            '        <step-length value="0.1"/>\n    </time>\n'
            '    <random_number>\n        <seed value="%d"/>\n    </random_number>\n'
            '    <output>\n        <fcd-output value="fcd.xml"/>\n    </output>\n'
            '</configuration>\n' % (end, seed))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", default=DEFAULT_OUT)
    ap.add_argument("--demand-scale", type=float, default=1.0)
    ap.add_argument("--seed", type=int, default=1, help="SUMO RNG seed written to the sumocfg")
    ap.add_argument("--end", type=int, default=900, help="simulation and flow end (s)")
    ap.add_argument("--netconvert", default=shutil.which("netconvert") or "netconvert")
    ap.add_argument("--ref-header", action="store_true", help="also write dense_ref.csv (header only)")
    args = ap.parse_args()
    if args.demand_scale <= 0:
        sys.exit("--demand-scale must be > 0")

    os.makedirs(args.out, exist_ok=True)
    plain_xml(args.out)
    run_netconvert(args.netconvert, args.out)
    check_net(os.path.join(args.out, "dense.net.xml"))
    write(os.path.join(args.out, "dense.rou.xml"), routes_xml(args.demand_scale, args.end))
    write(os.path.join(args.out, "dense.sumocfg"), sumocfg_xml(args.seed, args.end))
    if args.ref_header:
        write(os.path.join(args.out, "dense_ref.csv"), VISSIM_HEADER)

    per_dir = (THROUGH_VPH + TURN_VPH) * args.demand_scale
    print("wrote %s" % args.out)
    print("demand per direction: %.0f veh/h on 3 lanes = %.0f veh/h/lane at entry; "
          "through %.0f veh/h/lane on 2 lanes, turn %.0f veh/h on 1 lane"
          % (per_dir, per_dir / 3, THROUGH_VPH * args.demand_scale / 2, TURN_VPH * args.demand_scale))


if __name__ == "__main__":
    main()
