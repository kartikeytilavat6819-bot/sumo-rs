#!/usr/bin/env python3
"""Generate SUMO demand/config from VISSIM Project1."""
import argparse
import math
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


def route_seq(link, filtered, dest, edges, succ):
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
    return seq


def pt_lines(root, net_root, edges, succ, end):
    """VISSIM PT lines as SUMO buses with a timed stop: vTypes and vehicles (line 2 dwells on link 7)."""
    vtypes = {vt.get("no"): vt for vt in root.iter("vehicleType")}
    model_len = {m.get("no"): float(m.find(".//model2D3DSegment").get("length")) for m in root.iter("model2D3D")}
    model_of = {d.get("no"): d.find(".//model2D3DDistributionElement").get("model2D3D")
                for d in root.iter("model2D3DDistribution")}
    tmean = {td.get("no"): float(td.get("mean")) for td in root.iter("timeDistribution")}
    stops = {ps.get("no"): ps for ps in root.iter("ptStop")}
    link_len = {}
    for ln in root.iter("link"):
        pts = [(float(p.get("x")), float(p.get("y"))) for p in ln.iter("linkPolyPoint")]
        link_len[ln.get("no")] = sum(math.dist(pts[i], pts[i + 1]) for i in range(len(pts) - 1))
    lane_len = {}
    for ln in net_root.iter("lane"):
        lane_len.setdefault(ln.get("id").rsplit("_", 1)[0], float(ln.get("length")))
    types, vehs = [], []
    for pl in root.iter("ptLine"):
        vt = vtypes[pl.get("vehType")]
        speeds = [float(p.get("x")) for p in
                  root.find(".//desSpeedDistribution[@no='%s']" % pl.get("desSpeedDistr")).iter("speedDistributionDataPoint")]
        # shortcut: maxSpeed is the mean of the line's desired-speed distribution, not a per-bus sample
        vmax = (speeds[0] + speeds[-1]) / 2 / 3.6
        types.append('    <vType id="vissimBus_%s" vClass="bus" length="%.3f" maxSpeed="%.3f" carFollowModel="Wiedemann">\n'
                     '        <param key="vissimW74" value="true"/>\n'
                     '        <param key="w74ax" value="2.0"/>\n'
                     '        <param key="w74bxAdd" value="2.0"/>\n'
                     '        <param key="w74bxMult" value="3.0"/>\n'
                     '    </vType>'
                     % (pl.get("no"), model_len[model_of[vt.get("model2D3DDistr")]], vmax))
        keys = [r.get("key") for r in pl.findall("linkSeq/intObjectRef")]
        seq = route_seq(pl.get("entryLink"), [int(k) for k in keys if int(k) < 10000 and k in edges],
                        pl.get("destLink"), edges, succ)
        for dt in pl.iter("departureTime"):
            # shortcut: entry time = dep + mean of entryTmDistr (VISSIM samples a normal), sample per seed if needed
            dep = float(dt.get("dep")) + float(pl.get("entTmOffset")) + tmean[pl.get("entryTmDistr")]
            if dep >= end or len(seq) < 2:
                continue
            stop_lines = []
            for pls in pl.iter("ptLineStop"):
                ps = stops[pls.get("ptStop")]
                sl = ps.get("lane").split()[0]
                if pls.get("active") != "true" or int(sl) not in seq:
                    continue
                pos, stop_len = float(ps.get("pos")), float(ps.get("length"))
                # the SUMO net is ~0.3048x the VISSIM geometry, so SUMO buses reach stops ~3x too early.
                # Time the stop at VISSIM scale and drop it if it falls after the simulated window.
                # shortcut: drops line 1's stop on link 11 (VISSIM arrival ~64 s); remove once the net is imported at true scale
                path = [pl.get("entryLink")] + (keys[:keys.index(sl)] if sl in keys else keys)
                if dep + (sum(link_len[k] for k in path) + pos + stop_len) / vmax >= end:
                    continue
                # keep the stop in VISSIM metres so the 12 m bus fits on the edge (scaling it to the shrunken
                # SUMO lane left the bus body on node 1 and gridlocked it); clip to the lane
                ln_len = lane_len[sl]
                # dwellTmDef=CALCULATION with dwellTmIsAdd: clearance time + alighting (+ boarding) times
                # shortcut: boarding and door delays ignored (50 pax/h -> <1 boarder in 60 s), add them for longer runs
                dwell = float(vt.get("clearTmPT")) + float(dt.get("occup")) * float(pls.get("alightPerc")) * float(vt.get("alightTm"))
                stop_lines.append('        <stop lane="%s_0" startPos="%.2f" endPos="%.2f" duration="%.1f"/>'
                                  % (sl, min(pos, ln_len), min(pos + stop_len, ln_len), dwell))
            vehs.append((dep, '    <vehicle id="pt_%s_%s" type="vissimBus_%s" depart="%.1f" departLane="best" departSpeed="max">\n'
                              '        <route edges="%s"/>\n%s    </vehicle>'
                         % (pl.get("no"), dt.get("dep"), pl.get("no"), dep, " ".join(map(str, seq)),
                            "".join(s + "\n" for s in stop_lines))))
    return types, [v for _, v in sorted(vehs)]


def passive_nodes(root, net_root):
    """VISSIM conflict areas that are all PASSIVE mean nobody yields: return the SUMO merge/crossing junctions
    (more than one incoming lane) that should be unregulated (node 1 in Project1)."""
    if any(ca.get("status") != "PASSIVE" for ca in root.iter("conflictArea")):
        # shortcut: only the all-passive case is handled; map conflict areas to junctions per node if a net mixes them
        return []
    return [j.get("id") for j in net_root.iter("junction")
            if j.get("type") not in ("internal", "dead_end") and len(j.get("incLanes", "").split()) > 1]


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
            seq = route_seq(link, filtered, dest, edges, succ)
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

    pt_types, pt_vehs = pt_lines(root, net_tree.getroot(), edges, succ, 60)
    passive = passive_nodes(root, net_tree.getroot())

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
            for b in pt_types + dist_blocks + flow_blocks + pt_vehs:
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

        # applied by `netconvert -s Project1.net.xml -n Project1_passive.nod.xml` (see README)
        with open(os.path.join(OUTDIR, "Project1_passive.nod.xml"), "w", encoding="utf-8") as f:
            f.write("<nodes>\n%s</nodes>\n" % "".join('    <node id="%s" type="unregulated"/>\n' % n for n in passive))

    print("inputs: %d" % len(inputs))
    print("routes emitted: %d" % routes_emitted)
    print("skipped inputs: %d" % skipped)
    print("pt vehicles: %d" % len(pt_vehs))
    print("unregulated (passive conflict areas): %s" % " ".join(passive))


if __name__ == "__main__":
    main()
