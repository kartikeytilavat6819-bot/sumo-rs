#!/usr/bin/env python3
"""Generate SUMO demand/config from VISSIM Project1."""
import argparse
import os
import sys
import xml.etree.ElementTree as ET

INPX = r"D:\PROJECT1VISSIM\Project1.inpx"
NET = r"C:\Users\karti\AppData\Local\Temp\opencode\project1_sumo\Project1.net.xml"
OUTDIR = r"C:\Users\karti\AppData\Local\Temp\opencode\project1_sumo"


def parse_weight(rel_flow):
    for token in rel_flow.split():
        if ":" in token:
            return int(token.split(":", 1)[1])
    raise ValueError("no ':' in relFlow: %r" % rel_flow)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()

    # edges present in SUMO net
    net_tree = ET.parse(NET)
    edges = set()
    for e in net_tree.getroot().iter("edge"):
        edges.add(e.get("id"))

    inpx_tree = ET.parse(INPX)
    root = inpx_tree.getroot()

    # vehicle inputs
    inputs = []
    for vi in root.iter("vehicleInput"):
        vol_elem = vi.find("timeIntVehVols/timeIntervalVehVolume")
        if vol_elem is None:
            vol_elem = vi.find(".//timeIntervalVehVolume")
        inputs.append({
            "link": vi.get("link"),
            "volume": int(vol_elem.get("volume")),
            "vehComp": vol_elem.get("vehComp"),
        })

    # connector successors: VISSIM vehicles keep driving past a route's destLink
    succ = {}
    for ln in root.iter("link"):
        fl, tl = ln.find("fromLinkEndPt"), ln.find("toLinkEndPt")
        if fl is not None and tl is not None:
            succ.setdefault(int(fl.get("link")), set()).add(int(tl.get("link")))

    # routing decisions by decision link
    decisions = {}
    for dec in root.iter("vehicleRoutingDecisionStatic"):
        link = dec.get("link")
        routes = []
        for vr in dec.iter("vehicleRouteStatic"):
            keys = [int(ref.get("key")) for ref in vr.findall("linkSeq/intObjectRef")]
            filtered = [k for k in keys if k < 10000 and str(k) in edges]
            weight = parse_weight(vr.get("relFlow", ""))
            routes.append((filtered, weight, vr.get("destLink")))
        decisions[link] = routes

    skipped = 0
    routes_emitted = 0
    dist_blocks = []
    flow_blocks = []

    for inp in inputs:
        link = inp["link"]
        vol = inp["volume"]
        rts = decisions.get(link, [])
        valid = []
        for (filtered, w, dest) in rts:
            seq = []
            if link and link in edges:
                seq.append(int(link))
            for k in filtered:
                if k not in seq:
                    seq.append(k)
            if dest:
                d = int(dest)
                if str(d) in edges and d not in seq:
                    seq.append(d)
            # follow the only connector out of the route end (4->12->21, 7->22) until the network ends
            # shortcut: stops where a link has >1 successor (VISSIM picks one at random), add a split if a net needs it
            while seq and len(succ.get(seq[-1], ())) == 1:
                nxt = next(iter(succ[seq[-1]]))
                if str(nxt) not in edges or nxt in seq:
                    break
                seq.append(nxt)
            if len(seq) >= 2:
                valid.append((seq, w))
        if not valid:
            print("Warning: input link %s has no valid route; skipping" % link)
            skipped += 1
            continue
        routes_emitted += len(valid)
        dist_id = "rd_%s" % link
        route_lines = []
        for i, (edges_seq, w) in enumerate(valid, 1):
            rid = "r_%s_%d" % (link, i)
            route_lines.append(
                '        <route id="%s" edges="%s" probability="%s"/>'
                % (rid, " ".join(str(e) for e in edges_seq), w)
            )
        dist_blocks.append(
            '    <routeDistribution id="%s">\n%s\n    </routeDistribution>'
            % (dist_id, "\n".join(route_lines))
        )
        flow_blocks.append(
            '    <flow id="flow_%s" type="vissimCar" route="%s" vehsPerHour="%d" '
            'begin="0" end="60" departLane="best" departSpeed="max"/>'
            % (link, dist_id, vol)
        )

    if not args.check:
        os.makedirs(OUTDIR, exist_ok=True)
        rou_path = os.path.join(OUTDIR, "Project1.rou.xml")
        with open(rou_path, "w", encoding="utf-8") as f:
            f.write('<?xml version="1.0" encoding="UTF-8"?>\n')
            f.write("<routes>\n")
            f.write('    <vType id="vissimCar" carFollowModel="Wiedemann">\n')
            f.write('        <param key="vissimW74" value="true"/>\n')
            f.write('        <param key="w74ax" value="2.0"/>\n')
            f.write('        <param key="w74bxAdd" value="2.0"/>\n')
            f.write('        <param key="w74bxMult" value="3.0"/>\n')
            f.write("    </vType>\n")
            for b in dist_blocks:
                f.write(b + "\n")
            for b in flow_blocks:
                f.write(b + "\n")
            f.write("</routes>\n")

        cfg_path = os.path.join(OUTDIR, "Project1.sumocfg")
        with open(cfg_path, "w", encoding="utf-8") as f:
            f.write('<?xml version="1.0" encoding="UTF-8"?>\n')
            f.write("<configuration>\n")
            f.write("    <input>\n")
            f.write('        <net-file value="Project1.net.xml"/>\n')
            f.write('        <route-files value="Project1.rou.xml"/>\n')
            f.write("    </input>\n")
            f.write("    <time>\n")
            f.write('        <begin value="0"/>\n')
            f.write('        <end value="60"/>\n')
            f.write("    </time>\n")
            f.write("    <output>\n")
            f.write('        <fcd-output value="fcd.xml"/>\n')
            f.write("    </output>\n")
            f.write("</configuration>\n")

    print("inputs: %d" % len(inputs))
    print("routes emitted: %d" % routes_emitted)
    print("skipped inputs: %d" % skipped)


if __name__ == "__main__":
    main()
