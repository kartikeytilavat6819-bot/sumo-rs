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
        # PT stop approach: VISSIM brakes with the type's desired deceleration (Bus: -0.85 m/s^2); SUMO's default 4.5
        # stops the bus ~5 s earlier and starts its queue early (bus_stop_timing.md)
        decel = abs(float(root.find(".//desDecelerationFunction[@no='%s']//decelerationFunctionDataPoint" % vt.get("desDecelFunc")).get("y")))
        types.append('    <vType id="vissimBus_%s" vClass="bus" length="%.3f" maxSpeed="%.3f" decel="%.2f" carFollowModel="Wiedemann">\n'
                     '        <param key="vissimW74" value="true"/>\n'
                     '        <param key="w74ax" value="2.0"/>\n'
                     '        <param key="w74bxAdd" value="2.0"/>\n'
                     '        <param key="w74bxMult" value="3.0"/>\n'
                     '    </vType>'
                     % (pl.get("no"), model_len[model_of[vt.get("model2D3DDistr")]], vmax, decel))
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
                # shortcut: boarding ignored (50 pax/h -> <1 boarder in 60 s), add it for longer runs
                # + doorClosDur: the oracle buses dwell 48.6-52.7 s, mean 50.0 = 8 + 40 + 2
                dwell = (float(vt.get("clearTmPT")) + float(dt.get("occup")) * float(pls.get("alightPerc")) * float(vt.get("alightTm"))
                         + float(vt.get("doorClosDur")))
                stop_lines.append('        <stop lane="%s_0" startPos="%.2f" endPos="%.2f" duration="%.1f"/>'
                                  % (sl, min(pos, ln_len), min(pos + stop_len, ln_len), dwell))
            vehs.append((dep, '    <vehicle id="pt_%s_%s" type="vissimBus_%s" depart="%.1f" departLane="best" departSpeed="max">\n'
                              '        <route edges="%s"/>\n%s    </vehicle>'
                         % (pl.get("no"), dt.get("dep"), pl.get("no"), dep, " ".join(with_connectors(seq, edges)),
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


# SUMO vClass per VISSIM vehicle type of the Project1 compositions (100 car, 190 LGV, 200 HGV); 300 buses are PT lines
VCLASS = {"100": "passenger", "190": "delivery", "200": "truck"}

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
                # so trucks keep the class's default decel; map them if HGV braking matters
                accel = func_mean(root, "desAccelerationFunction", vt.get("desAccelFunc"), speed_dist(root, sd_no)[0])
                types[tid] = ('    <vType id="%s" vClass="%s" length="%.3f" accel="%.3f" speedFactor="%s" carFollowModel="Wiedemann">\n'
                              '%s    </vType>' % (tid, VCLASS.get(vt.get("no"), "passenger"), length, accel,
                                                 speed_factor(root, sd_no), W74_PARAMS))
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


# options netconvert records when it loads a .net.xml; the plain round trip in split_passive_nodes() must repeat them
NET_OPTS = ["--offset.disable-normalization", "true", "--no-turnarounds", "true", "--geometry.avoid-overlap", "false",
            "--geometry.min-radius.fix.railways", "false", "--geometry.max-grade.fix", "false"]


def split_passive_nodes(netconvert, nodes):
    """Rebuild NET with each passive node replaced by diverge nodes d<from>, one connector edge c<from>_<to> per
    connection (shape and speed of its internal lane) and merge nodes m<to> (right_before_left + pass: nobody yields,
    and every foe merges into the same lane). VISSIM connectors become normal edges, so queues on two connectors stand
    side by side as in VISSIM, and SUMO's sameTarget logic only couples vehicles on the short merge internal lanes.
    Kept as one junction, a queue on one 20-40 m internal lane holds every merging lane single file
    (node1_poisson_collisions.md). Returns the merge node ids."""
    prefix = os.path.join(OUTDIR, "Project1_split")
    # connector shapes from an unregulated node: no internal junction splits a left turn, and it is the geometry the
    # adopted demand was calibrated on (project1_demand.md)
    with open(prefix + "_unreg.nod.xml", "w", encoding="utf-8") as f:
        f.write("<nodes>\n%s</nodes>\n" % "".join('    <node id="%s" type="unregulated"/>\n' % n for n in nodes))
    subprocess.run([netconvert, "-s", NET, "-n", prefix + "_unreg.nod.xml", "-o", NET, "--plain-output-prefix", prefix,
                    "--offset.disable-normalization", "true"], check=True)
    net = ET.parse(NET).getroot()
    lanes = {ln.get("id"): ln for ln in net.iter("lane")}
    nod, edg, con = (ET.parse("%s.%s.xml" % (prefix, k)).getroot() for k in ("nod", "edg", "con"))
    shape = {e.get("id"): e.get("shape", "").split() for e in edg.iter("edge")}
    merges = []
    for node in nodes:
        cons = [c for c in net.iter("connection")
                if c.get("via", "").startswith(":%s_" % node) and not c.get("from").startswith(":")]
        assert not any(c.get("from").startswith(":%s_" % node) and c.get("via") for c in net.iter("connection")),             "passive node %s: a connection continues over an internal junction" % node
        froms, tos = {c.get("from") for c in cons}, {c.get("to") for c in cons}
        nod.remove(next(n for n in nod.iter("node") if n.get("id") == node))
        for c in list(con):
            if c.get("from") in froms and c.get("to") in tos:
                con.remove(c)
        for e in edg.iter("edge"):
            if e.get("to") == node:
                e.set("to", "d" + e.get("id"))
            if e.get("from") == node:
                e.set("from", "m" + e.get("id"))
        for ids, kind, end in ((sorted(froms), "d", -1), (sorted(tos), "m", 0)):
            for e in ids:
                x, y = shape[e][end].split(",")  # the node sits where the VISSIM link ends / starts
                ET.SubElement(nod, "node", id=kind + e, x=x, y=y, type="priority" if kind == "d" else "right_before_left")
        merges += ["m" + t for t in sorted(tos)]
        for c in cons:
            f, t, ln = c.get("from"), c.get("to"), lanes[c.get("via")]
            cid = "c%s_%s" % (f, t)
            pts = [tuple(map(float, q.split(","))) for q in ln.get("shape").split()]
            clen = sum(math.dist(a, b) for a, b in zip(pts, pts[1:]))  # VISSIM connector length (junction trimming would cut ~20 m)
            ET.SubElement(edg, "edge", {"id": cid, "from": "d" + f, "to": "m" + t, "priority": "-1", "numLanes": "1",
                                        "speed": ln.get("speed"), "shape": ln.get("shape"), "spreadType": "center", "length": "%.2f" % clen,
                                        "width": ln.get("width")})
            # connection speeds keep the internal lane's curve speed (netconvert would re-limit the new short turns)
            ET.SubElement(con, "connection", {"from": f, "to": cid, "fromLane": c.get("fromLane"), "toLane": "0",
                                              "speed": ln.get("speed")})
            ET.SubElement(con, "connection", {"from": cid, "to": t, "fromLane": "0", "toLane": c.get("toLane"),
                                              "pass": "true", "speed": ln.get("speed")})
    for k, r in (("nod", nod), ("edg", edg), ("con", con)):
        ET.ElementTree(r).write("%s.%s.xml" % (prefix, k), encoding="utf-8", xml_declaration=True)
    subprocess.run([netconvert, "-n", prefix + ".nod.xml", "-e", prefix + ".edg.xml", "-x", prefix + ".con.xml",
                    "-o", NET] + NET_OPTS, check=True)
    return merges


def with_connectors(seq, edges):
    """route edge ids with the connector edge c<a>_<b> of a split passive node between a and b"""
    out = [str(seq[0])]
    for a, b in zip(seq, seq[1:]):
        if "c%s_%s" % (a, b) in edges:
            out.append("c%s_%s" % (a, b))
        out.append(str(b))
    return out


def curve_speed(pts, radius):
    """VISSIM curve-speed function (x radius m, y km/h, linear between points, clamped at the ends) at `radius`."""
    if radius <= pts[0][0]:
        return pts[0][1]
    for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
        if radius <= x1:
            return y0 + (y1 - y0) * (radius - x0) / (x1 - x0)
    return pts[-1][1]


def curve_caps(root, veh_type="100"):
    """{connector link no: km/h}: the car curve-speed function at the smallest radius of the connector's BRAKE
    polyline points (radiusEffect="BRAKE"; points without `rad` are straight)."""
    fno = root.find(".//vehicleType[@no='%s']" % veh_type).get("desCurveSpeedFunc")
    pts = [(float(p.get("x")), float(p.get("y"))) for p in
           root.find(".//curvSpeedFunc[@no='%s']" % fno).iter("curvSpeedFuncDataPt")]
    caps = {}
    for ln in root.iter("link"):
        if ln.find("fromLinkEndPt") is None:
            continue  # not a connector
        rads = [float(p.get("rad")) for p in ln.iter("linkPolyPoint") if p.get("radiusEffect") == "BRAKE" and p.get("rad")]
        if rads:
            caps[ln.get("no")] = curve_speed(pts, min(rads))
    return caps


def apply_curve_caps(net_text, root, lane_kmh):
    """Cap the speed of each connector's lane (SUMO internal lane of its connection, or the c<from>_<to> edge of a
    split passive node) at its curve speed when that is below the lane speed. Returns (net_text, {link: km/h})."""
    net = ET.fromstring(net_text)
    lanes = {ln.get("id"): ln for ln in net.iter("lane")}
    ends = {ln.get("no"): (ln.find("fromLinkEndPt").get("link"), ln.find("toLinkEndPt").get("link"))
            for ln in root.iter("link") if ln.find("fromLinkEndPt") is not None and ln.find("toLinkEndPt") is not None}
    applied = {}
    for no, kmh in curve_caps(root).items():
        f, t = ends[no]
        ids = [c.get("via") + "" for c in net.iter("connection") if c.get("from") == f and c.get("to") == t and c.get("via")]
        ids += ["c%s_%s_0" % (f, t)] if "c%s_%s_0" % (f, t) in lanes else []
        if kmh < lane_kmh and ids:
            for i in ids:
                text = re.search(r'(<lane id="%s" [^>]*?speed=")[^"]*"' % re.escape(i), net_text)
                net_text = net_text[:text.start()] + text.group(1) + "%.2f\"" % (kmh / 3.6) + net_text[text.end():]
            applied[no] = kmh
    return net_text, applied


def merge_only_foes(net_text, nodes):
    """Keep only foes that merge into the same lane at passive nodes. VISSIM vehicles do not enter an occupied
    merge (no side-by-side pairs at a connector end in the oracle) but ignore crossers on a passive area. On the merge
    nodes of split_passive_nodes() every foe already merges, so this only checks that nobody yields."""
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
    assert round(curve_speed([(5, 8.603621), (10, 16.407384)], 5), 6) == 8.603621  # VISSIM car curve function 1
    assert abs(curve_speed([(5, 8.603621), (10, 16.407384)], 8.8569156815727315) / 3.6 * 2.2369362920544 - 9.08) < 0.02
    inpx_tree = ET.parse(INPX)
    root = inpx_tree.getroot()
    passive = []
    if args.netconvert:
        import_net(args.netconvert)
        passive = passive_nodes(root, ET.parse(NET).getroot())
        merges = split_passive_nodes(args.netconvert, passive)
        with open(NET, encoding="utf-8") as f:
            net_text = merge_only_foes(f.read(), merges)
        net_text, caps = apply_curve_caps(net_text, root, LANE_KMH)
        print("curve caps [km/h]:", {k: round(v, 2) for k, v in caps.items()})
        with open(NET, "w", encoding="utf-8") as f:
            f.write(net_text)

    # edges present in SUMO net
    net_tree = ET.parse(NET)
    edges = set()
    for e in net_tree.getroot().iter("edge"):
        edges.add(e.get("id"))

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
                % (rid, " ".join(with_connectors(edges_seq, edges)), w)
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
            'begin="0" end="330" departLane="best" departSpeed="desired"/>'  # 330 = run window (-e 330), cal-6 protocol
            % (link, comp_ids[inp["vehComp"]], dist_id, vol / 3600.0)
        )

    pt_types, pt_vehs = pt_lines(root, net_tree.getroot(), edges, succ, 60)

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


    print("inputs: %d" % len(inputs))
    print("routes emitted: %d" % routes_emitted)
    print("skipped inputs: %d" % skipped)
    print("pt vehicles: %d" % len(pt_vehs))
    print("passive nodes split into connector edges (no yielding, merge foes only): %s" % " ".join(passive))


if __name__ == "__main__":
    main()
