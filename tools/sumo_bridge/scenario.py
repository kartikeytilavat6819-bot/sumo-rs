"""Compile a P10 scenario document into netconvert/sumo input files.

Compiled today: nodes, edges (lane count, per-lane width, speed limit), demand
flows and the traffic-light nodes named by a signal plan (so netconvert builds a
program for them).

Not compiled (documented in README.md): signal phase timings and movements, lane
`use`/`direction`, transit stops and lines.  Signals are controlled at runtime
over TraCI; the rest has no SUMO counterpart until the scenario->SUMO compiler
maps it (MVP spec gap G5).
"""
import hashlib
import json
import os
import subprocess

VTYPES = {
    "passenger": "",
    "truck": ' length="12"',
    "bus": ' length="12"',
    "bicycle": ' width="0.8"',
}


class CompileError(RuntimeError):
    """The scenario cannot be compiled or a tool exited with an error."""


def num(value):
    """Stable, short number text for SUMO XML (no trailing `.0`, no exponent)."""
    text = ("%.6f" % float(value)).rstrip("0").rstrip(".")
    return text if text not in ("", "-0") else "0"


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
            lines.append('    <lane index="%d" width="%s"/>' % (index, num(lane["width_m"])))
        lines.append("  </edge>")
    lines.append("</edges>")
    return "\n".join(lines) + "\n"


def routes_xml(scenario):
    lines = ['<?xml version="1.0" encoding="UTF-8"?>', "<routes>"]
    for name, extra in VTYPES.items():
        lines.append('  <vType id="%s" vClass="%s"%s/>' % (name, name, extra))
    for flow in scenario["demand"]["flows"]:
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
