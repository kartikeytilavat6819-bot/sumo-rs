"""Compile a P10 scenario document into netconvert/sumo input files.

Compiled today: nodes, edges (lane count, per-lane width, speed limit, bus and
bicycle lanes as `allow`), demand flows and the traffic-light nodes named by a
signal plan (so netconvert builds a program for them).

Not compiled (documented in README.md): signal phase timings and movements, lane
`direction`, transit stops and lines.  Signals are controlled at runtime
over TraCI; the rest has no SUMO counterpart until the scenario->SUMO compiler
maps it (MVP spec gap G5).
"""
import hashlib
import json
import os
import re
import subprocess

VTYPES = {
    "passenger": "",
    "truck": ' length="12"',
    "bus": ' length="12"',
    "bicycle": ' width="0.8"',
}


#: Lane `use` -> SUMO lane `allow`; general/parking lanes keep netconvert's default.
LANE_ALLOW = {"bus": "bus", "bicycle": "bicycle"}


class CompileError(RuntimeError):
    """The scenario cannot be compiled or a tool exited with an error."""


def num(value):
    """Stable, short number text for SUMO XML (no trailing `.0`, no exponent)."""
    text = ("%.6f" % float(value)).rstrip("0").rstrip(".")
    return text if text not in ("", "-0") else "0"


#: Ids are written into XML attributes unescaped, so a browser-supplied id must be plain.
ID_PATTERN = re.compile(r"^[A-Za-z0-9_.:-]+$")


def _is_number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool) and value == value


def validate_scenario(document):
    """Return P10-style issues (`{"path", "message"}`) that stop a compile; [] when it is usable.

    This guards the browser->bridge boundary: anything that would produce bad
    XML, a netconvert failure or a run with no defined window is rejected here.
    """
    issues = []

    def issue(path, message):
        issues.append({"path": path, "message": message})

    def check_id(path, value):
        if not isinstance(value, str) or not ID_PATTERN.match(value):
            issue(path, "must be a non-empty id of letters, digits, '_', '.', ':' or '-'")
            return False
        return True

    def positive(path, value):
        if not _is_number(value) or value <= 0:
            issue(path, "must be a positive number")

    if not isinstance(document, dict):
        return [{"path": "", "message": "scenario must be a JSON object"}]
    if document.get("schema_version") != 1:
        issue("schema_version", "must be 1")
    revision = document.get("revision")
    if not isinstance(revision, int) or isinstance(revision, bool) or revision < 1:
        issue("revision", "must be an integer >= 1")

    road = document.get("road")
    nodes = road.get("nodes") if isinstance(road, dict) else None
    edges = road.get("edges") if isinstance(road, dict) else None
    node_ids = set()
    if not isinstance(nodes, list) or not nodes:
        issue("road.nodes", "must be a non-empty list")
        nodes = []
    for index, node in enumerate(nodes):
        path = "road.nodes[%d]" % index
        if not isinstance(node, dict):
            issue(path, "must be an object")
            continue
        if check_id(path + ".id", node.get("id")):
            node_ids.add(node["id"])
        position = node.get("position")
        if not isinstance(position, dict) or not all(
                _is_number(position.get(axis)) for axis in ("x", "y")):
            issue(path + ".position", "needs numeric x and y")
        elif "z" in position and position["z"] is not None and not _is_number(position["z"]):
            issue(path + ".position.z", "must be a number")
    edge_ids = set()
    if not isinstance(edges, list) or not edges:
        issue("road.edges", "must be a non-empty list")
        edges = []
    for index, edge in enumerate(edges):
        path = "road.edges[%d]" % index
        if not isinstance(edge, dict):
            issue(path, "must be an object")
            continue
        if check_id(path + ".id", edge.get("id")):
            edge_ids.add(edge["id"])
        for end in ("from_node", "to_node"):
            if edge.get(end) not in node_ids:
                issue(path + "." + end, "must name a node in road.nodes")
        positive(path + ".speed_limit_mps", edge.get("speed_limit_mps"))
        lanes = edge.get("lanes")
        if not isinstance(lanes, list) or not lanes:
            issue(path + ".lanes", "must be a non-empty list")
            continue
        for lane_index, lane in enumerate(lanes):
            lane_path = "%s.lanes[%d]" % (path, lane_index)
            if not isinstance(lane, dict):
                issue(lane_path, "must be an object")
                continue
            positive(lane_path + ".width_m", lane.get("width_m"))

    demand = document.get("demand")
    flows = demand.get("flows") if isinstance(demand, dict) else None
    if not isinstance(flows, list):
        issue("demand.flows", "must be a list")
        flows = []
    for index, flow in enumerate(flows):
        path = "demand.flows[%d]" % index
        if not isinstance(flow, dict):
            issue(path, "must be an object")
            continue
        check_id(path + ".id", flow.get("id"))
        for end in ("origin_edge", "destination_edge"):
            if flow.get(end) not in edge_ids:
                issue(path + "." + end, "must name an edge in road.edges")
        if flow.get("vehicle_type") not in VTYPES:
            issue(path + ".vehicle_type", "must be one of %s" % ", ".join(sorted(VTYPES)))
        count = flow.get("count")
        if not isinstance(count, int) or isinstance(count, bool) or count <= 0:
            issue(path + ".count", "must be a positive integer")
        positive(path + ".interval_s", flow.get("interval_s"))
        start = flow.get("start_s")
        if not _is_number(start) or start < 0:
            issue(path + ".start_s", "must be a number >= 0")

    signals = document.get("signals")
    plans = signals.get("plans") if isinstance(signals, dict) else None
    if not isinstance(plans, list):
        issue("signals.plans", "must be a list")
        plans = []
    for index, plan in enumerate(plans):
        if not isinstance(plan, dict) or plan.get("node_id") not in node_ids:
            issue("signals.plans[%d].node_id" % index, "must name a node in road.nodes")

    simulation = document.get("simulation")
    if not isinstance(simulation, dict):
        issue("simulation", "must be an object")
    else:
        begin, end = simulation.get("begin_s"), simulation.get("end_s")
        if not _is_number(begin) or begin < 0:
            issue("simulation.begin_s", "must be a number >= 0")
        elif not _is_number(end) or end <= begin:
            issue("simulation.end_s", "must be a number after begin_s")
        positive("simulation.step_s", simulation.get("step_s"))
        seed = simulation.get("random_seed")
        if not isinstance(seed, int) or isinstance(seed, bool) or seed < 0:
            issue("simulation.random_seed", "must be an integer >= 0")
    return issues


def load_scenario(path):
    with open(path, "r", encoding="utf-8") as handle:
        scenario = json.load(handle)
    if scenario.get("schema_version") != 1:
        raise CompileError(
            "scenario schema_version %r is not supported (expected 1)"
            % (scenario.get("schema_version"),)
        )
    return scenario


def canonical_json(document):
    """Canonical JSON text: sorted keys, no padding, UTF-8.

    Python's float repr is the shortest round-trip form, which is also what
    serde_json writes, so the hash matches the Rust side for the values a
    scenario uses. Cross-language bit-identity is not claimed.
    """
    return json.dumps(document, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def scenario_hash(document):
    """SHA-256 hex over the canonical scenario document (MVP spec section 9)."""
    return hashlib.sha256(canonical_json(document).encode("utf-8")).hexdigest()


def nodes_xml(scenario):
    tls_nodes = {plan["node_id"] for plan in scenario["signals"]["plans"]}
    lines = ['<?xml version="1.0" encoding="UTF-8"?>', "<nodes>"]
    for node in scenario["road"]["nodes"]:
        position = node["position"]
        attrs = 'id="%s" x="%s" y="%s"' % (node["id"], num(position["x"]), num(position["y"]))
        if position.get("z"):
            attrs += ' z="%s"' % num(position["z"])
        if node["id"] in tls_nodes:
            attrs += ' type="traffic_light"'
        lines.append("  <node %s/>" % attrs)
    lines.append("</nodes>")
    return "\n".join(lines) + "\n"


def edges_xml(scenario):
    lines = ['<?xml version="1.0" encoding="UTF-8"?>', "<edges>"]
    for edge in scenario["road"]["edges"]:
        lanes = edge["lanes"]
        if not lanes:
            raise CompileError("edge '%s' has no lanes" % edge["id"])
        lines.append(
            '  <edge id="%s" from="%s" to="%s" numLanes="%d" speed="%s">'
            % (edge["id"], edge["from_node"], edge["to_node"], len(lanes),
               num(edge["speed_limit_mps"]))
        )
        for index, lane in enumerate(lanes):
            allow = LANE_ALLOW.get(lane.get("use"))
            lines.append('    <lane index="%d" width="%s"%s/>'
                         % (index, num(lane["width_m"]), ' allow="%s"' % allow if allow else ""))
        lines.append("  </edge>")
    lines.append("</edges>")
    return "\n".join(lines) + "\n"


def routes_xml(scenario):
    lines = ['<?xml version="1.0" encoding="UTF-8"?>', "<routes>"]
    for name, extra in VTYPES.items():
        lines.append('  <vType id="%s" vClass="%s"%s/>' % (name, name, extra))
    # sumo ignores a route-file entry that departs before the previous one
    # ("Route file should be sorted by departure time"), so emit by start time.
    # determinism: sorted() is stable, so equal start times keep authored order.
    for flow in sorted(scenario["demand"]["flows"], key=lambda flow: float(flow["start_s"])):
        count = int(flow["count"])
        if count <= 0:
            continue
        interval = float(flow["interval_s"])
        if interval <= 0:
            raise CompileError("flow '%s' has a non-positive interval_s" % flow["id"])
        begin = float(flow["start_s"])
        lines.append(
            '  <flow id="%s" type="%s" from="%s" to="%s" begin="%s" end="%s" number="%d"/>'
            % (flow["id"], flow["vehicle_type"], flow["origin_edge"],
               flow["destination_edge"], num(begin), num(begin + count * interval), count)
        )
    lines.append("</routes>")
    return "\n".join(lines) + "\n"


def write_file(path, text):
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(text)


def run_tool(command):
    """Run netconvert/sumo and turn a non-zero exit into a CompileError."""
    result = subprocess.run(command, capture_output=True, text=True)
    if result.returncode != 0:
        detail = (result.stderr or result.stdout or "").strip()
        raise CompileError(
            "%s failed (exit %d)%s"
            % (os.path.basename(command[0]), result.returncode, ": " + detail if detail else "")
        )
    return result


def compile_network(scenario, netconvert_bin, out_dir):
    """Write the node/edge files, run netconvert, return the network path."""
    os.makedirs(out_dir, exist_ok=True)
    node_path = os.path.join(out_dir, "nodes.nod.xml")
    edge_path = os.path.join(out_dir, "edges.edg.xml")
    net_path = os.path.join(out_dir, "net.net.xml")
    write_file(node_path, nodes_xml(scenario))
    write_file(edge_path, edges_xml(scenario))
    run_tool([netconvert_bin, "--node-files", node_path, "--edge-files", edge_path,
              "--output-file", net_path])
    if not os.path.exists(net_path):
        raise CompileError("netconvert wrote no network to %s" % net_path)
    return net_path


def compile_scenario(scenario, netconvert_bin, out_dir):
    """Compile a scenario document into a network and routes file."""
    net_path = compile_network(scenario, netconvert_bin, out_dir)
    route_path = os.path.join(out_dir, "routes.rou.xml")
    write_file(route_path, routes_xml(scenario))
    return {"net": net_path, "routes": route_path}
