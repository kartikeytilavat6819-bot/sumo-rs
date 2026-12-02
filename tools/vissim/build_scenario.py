#!/usr/bin/env python3
"""Generate SUMO demand/config from VISSIM Project1."""
import argparse
import math
import os
import re
import subprocess
import sys
import xml.etree.ElementTree as ET

INPX = r"D:\PROJECT1VISSIM\Project1.inpx"
NET = r"C:\Users\karti\AppData\Local\Temp\opencode\project1_sumo\Project1.net.xml"
OUTDIR = r"C:\Users\karti\AppData\Local\Temp\opencode\project1_sumo"
LANE_KMH = 58  # --vissim.default-speed: the speed of every Project1 lane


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
                # .inpx stop positions are metres like the net; clip to the lane (netconvert trims edges at junctions)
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


def import_net(netconvert):
    """Import INPX into NET (.inpx geometry is metres; unitLenShort is only VISSIM's display unit)."""
    os.makedirs(OUTDIR, exist_ok=True)
    subprocess.run([netconvert, "--vissim-file", INPX, "--output-file", NET, "--ignore-errors",
                    "--vissim.default-speed", str(LANE_KMH)], check=True)


def speed_dist(root, dist):
    """Mean, sd and range [km/h] of a VISSIM desired-speed distribution (piecewise-linear CDF: uniform segments)."""
    pts = [(float(p.get("x")), float(p.get("fx"))) for p in
           root.find(".//desSpeedDistribution[@no='%s']" % dist).iter("speedDistributionDataPoint")]
    segs = [(f1 - f0, x0, x1) for (x0, f0), (x1, f1) in zip(pts, pts[1:])]
    mean = sum(w * (a + b) / 2 for w, a, b in segs)
    sd = math.sqrt(sum(w * (a * a + a * b + b * b) / 3 for w, a, b in segs) - mean * mean)
    return mean, sd, pts[0][0], pts[-1][0]


def speed_factor(root, dist):
    """VISSIM desired-speed distribution `dist` as a SUMO speedFactor relative to LANE_KMH."""
    mean, sd, lo, hi = speed_dist(root, dist)
    # shortcut: the port's speedFactor parses only norm/normc, so uniform 48-58 km/h becomes a bounded normal with
    # the same mean, sd and range; use the exact shape once a uniform distribution is supported
    return "normc(%.4f,%.4f,%.4f,%.4f)" % (mean / LANE_KMH, sd / LANE_KMH, lo / LANE_KMH, hi / LANE_KMH)


W74_PARAMS = ('        <param key="vissimW74" value="true"/>\n'
              '        <param key="w74ax" value="2.0"/>\n'
              '        <param key="w74bxAdd" value="2.0"/>\n'
              '        <param key="w74bxMult" value="3.0"/>\n')


def func_mean(root, tag, no, v_hi):
    """Mean of a VISSIM speed-dependent acceleration function (y over x in km/h, linear between points) on [0, v_hi]."""
    pts = [(float(p.get("x")), float(p.get("y"))) for p in
           root.find(".//%s[@no='%s']" % (tag, no)).iter("accelerationFunctionDataPoint")]
    area = 0.0
    for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
        if x0 >= v_hi:
            break
        xe = min(x1, v_hi)
        ye = y0 + (y1 - y0) * (xe - x0) / (x1 - x0)
        area += (xe - x0) * (y0 + ye) / 2
    return area / v_hi


def vehicle_types(root, comp_nos):
    """One SUMO vType per VISSIM (vehicle type, desired-speed distribution) used by the compositions `comp_nos`, and
    one vTypeDistribution per composition with VISSIM's relative flows. Returns (blocks, {comp_no: distribution id})."""
    vtypes = {vt.get("no"): vt for vt in root.iter("vehicleType")}
    models = {m.get("no"): sum(float(s.get("length")) for s in m.iter("model2D3DSegment")) for m in root.iter("model2D3D")}
    mdist = {d.get("no"): [(e.get("model2D3D"), float(e.get("share"))) for e in d.iter("model2D3DDistributionElement")]
             for d in root.iter("model2D3DDistribution")}
    types, dists, ids = {}, [], {}
    for vc in root.iter("vehicleComposition"):
        if vc.get("no") not in comp_nos:
            continue
        members = []
        for rf in vc.iter("vehicleCompositionRelativeFlow"):
            vt, sd_no = vtypes[rf.get("vehType")], rf.get("desSpeedDistr")
            tid = "vissim_%s_%s" % (vt.get("no"), sd_no)
            if tid not in types:
                # shortcut: one length per VISSIM type (share-weighted mean over its 2D/3D models, articulated
                # segments summed), not a per-vehicle model draw; split into one vType per model if lengths matter
                ms = mdist[vt.get("model2D3DDistr")]
                length = sum(models[m] * w for m, w in ms) / sum(w for _, w in ms)
                # SUMO has one `accel`: VISSIM's desired-acceleration function averaged over 0..mean desired speed
                # shortcut: VISSIM's maximum-acceleration and deceleration functions are not mapped (SUMO defaults),
                # nor is vClass (all passenger); map them if HGV braking or lane permissions matter
                accel = func_mean(root, "desAccelerationFunction", vt.get("desAccelFunc"), speed_dist(root, sd_no)[0])
                types[tid] = ('    <vType id="%s" length="%.3f" accel="%.3f" speedFactor="%s" carFollowModel="Wiedemann">\n'
                              '%s    </vType>' % (tid, length, accel, speed_factor(root, sd_no), W74_PARAMS))
            members.append((tid, float(rf.get("relFlow"))))
        ids[vc.get("no")] = "vcomp_%s" % vc.get("no")
        dists.append('    <vTypeDistribution id="%s" vTypes="%s" probabilities="%s"/>'
                     % (ids[vc.get("no")], " ".join(t for t, _ in members), " ".join("%g" % w for _, w in members)))
    return list(types.values()) + dists, ids


def passive_nodes(root, net_root):
    """VISSIM conflict areas that are all PASSIVE mean nobody yields: return the SUMO merge/crossing junctions
    (more than one incoming lane) that get passive_node_files() (node 1 in Project1)."""
    if any(ca.get("status") != "PASSIVE" for ca in root.iter("conflictArea")):
        # shortcut: only the all-passive case is handled; map conflict areas to junctions per node if a net mixes them
        return []
    return [j.get("id") for j in net_root.iter("junction")
            if j.get("type") not in ("internal", "dead_end") and len(j.get("incLanes", "").split()) > 1]


def passive_node_files(net_root, nodes):
    """(nod.xml, con.xml) text for passive nodes: right_before_left (no internal junctions) with pass on every
    connection, so nobody yields. Not `unregulated`: that leaves links without foes, so vehicles merging into one
    lane from different internal lanes never see each other and overlap (node1_collisions.md)."""
    vias = {":%s_" % n for n in nodes}
    cons = [c for c in net_root.iter("connection")
            if not c.get("from").startswith(":") and c.get("via", "").rsplit("_", 2)[0] + "_" in vias]
    nod = "<nodes>\n%s</nodes>\n" % "".join('    <node id="%s" type="right_before_left"/>\n' % n for n in nodes)
    con = "<connections>\n%s</connections>\n" % "".join(
        '    <connection from="%s" to="%s" fromLane="%s" toLane="%s" pass="true"/>\n'
        % (c.get("from"), c.get("to"), c.get("fromLane"), c.get("toLane")) for c in cons)
    return nod, con


def merge_only_foes(net_text, nodes):
    """Keep only foes that merge into the same lane at passive nodes. VISSIM vehicles do not enter an occupied
    merge (no side-by-side pairs at a connector end in the oracle) but ignore crossers on a passive area."""
    target = {m.group(3): (m.group(1), m.group(2)) for m in re.finditer(
        r'<connection from="[^:"][^"]*" to="([^"]+)" fromLane="\d+" toLane="(\d+)"[^>]*via="([^"]+)"', net_text)}
    for node in nodes:
        j = re.search(r'<junction id="%s" [^>]*intLanes="([^"]*)"[^>]*>(.*?)</junction>' % re.escape(node), net_text, re.S)
        tgt = [target[lane] for lane in j.group(1).split()]
        n = len(tgt)

        def keep(m):
            bits = "".join(b if b == "1" and tgt[n - 1 - k] == tgt[int(m.group(2))] else "0"
                           for k, b in enumerate(m.group(3)))  # foes bit k counts from the right
            return m.group(1) + bits + '"'

        body, count = re.subn(r'(<request index="(\d+)"\s+response="0+" foes=")([01]+)"', keep, j.group(2))
        assert count == n, "passive node %s: %d of %d requests have an all-zero response" % (node, count, n)
        net_text = net_text[:j.start(2)] + body + net_text[j.end(2):]
    return net_text


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--netconvert", help="netconvert exe: re-import NET from INPX first, then apply passive nodes")
    args = parser.parse_args()
    if args.netconvert:
        import_net(args.netconvert)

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
            "volType": vol_elem.get("volType"),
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

    vtype_blocks, comp_ids = vehicle_types(root, {inp["vehComp"] for inp in inputs})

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
        # VISSIM volType="STOCHASTIC": Poisson arrivals at the hourly volume, i.e. exponential headways with rate
        # vol/3600 per s, drawn from the sim's flow RNG (so each --seed gives a different arrival stream)
        if inp["volType"] != "STOCHASTIC":
            # shortcut: VISSIM's EXACT volumes would need evenly spaced insertion (vehsPerHour); only STOCHASTIC is used
            print("Warning: input link %s volType %s generated as Poisson arrivals" % (link, inp["volType"]))
        # departSpeed="desired": VISSIM enters vehicles at their desired speed and holds them back while that is
        # unsafe; "max" squeezes a slower car into a short Poisson gap and Wiedemann then brakes it at 9 m/s^2
        flow_blocks.append(
            '    <flow id="flow_%s" type="%s" route="%s" period="exp(%.6f)" '
            'begin="0" end="60" departLane="best" departSpeed="desired"/>'
            % (link, comp_ids[inp["vehComp"]], dist_id, vol / 3600.0)
        )

    pt_types, pt_vehs = pt_lines(root, net_tree.getroot(), edges, succ, 60)
    passive = passive_nodes(root, net_tree.getroot())

    if not args.check:
        os.makedirs(OUTDIR, exist_ok=True)
        rou_path = os.path.join(OUTDIR, "Project1.rou.xml")
        with open(rou_path, "w", encoding="utf-8") as f:
            f.write('<?xml version="1.0" encoding="UTF-8"?>\n')
            f.write("<routes>\n")
            # VISSIM vehicle types (length, accel, desired speed instead of SUMO's normc(1,0.1) around the 58 km/h lane
            # speed) mixed by each input's vehicle composition
            for b in vtype_blocks + pt_types + dist_blocks + flow_blocks + pt_vehs:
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

        # applied with --netconvert: `netconvert -s NET -n Project1_passive.nod.xml -x Project1_passive.con.xml`, then
        # merge_only_foes() on its output (netconvert alone keeps crossing foes, and SUMO brakes for crossers)
        nod_path = os.path.join(OUTDIR, "Project1_passive.nod.xml")
        con_path = os.path.join(OUTDIR, "Project1_passive.con.xml")
        nod, con = passive_node_files(net_tree.getroot(), passive)
        for path, text in ((nod_path, nod), (con_path, con)):
            with open(path, "w", encoding="utf-8") as f:
                f.write(text)
        if args.netconvert:
            subprocess.run([args.netconvert, "-s", NET, "-n", nod_path, "-x", con_path, "-o", NET], check=True)
            with open(NET, encoding="utf-8") as f:
                net_text = merge_only_foes(f.read(), passive)
            with open(NET, "w", encoding="utf-8") as f:
                f.write(net_text)

    print("inputs: %d" % len(inputs))
    print("routes emitted: %d" % routes_emitted)
    print("skipped inputs: %d" % skipped)
    print("pt vehicles: %d" % len(pt_vehs))
    print("passive nodes (no yielding, merge foes only): %s" % " ".join(passive))


if __name__ == "__main__":
    main()
