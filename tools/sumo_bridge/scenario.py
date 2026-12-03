"""Compile a P10 scenario document into netconvert/sumo input files.

Compiled today: nodes, edges (lane count, per-lane width, speed limit, bus and
bicycle lanes as `allow`), demand flows and the traffic-light nodes named by a
signal plan (so netconvert builds a program for them). A buffered or separated
bicycle lane compiles with its buffer width added to the lane width: that is
the physical space a cyclist occupies. Painted bicycle lanes keep their width.

Not compiled (documented in README.md): signal phase timings and movements, lane
`direction`, transit stops and lines.  Signals are controlled at runtime
over TraCI; the rest has no SUMO counterpart until the scenario->SUMO compiler
maps it (MVP spec gap G5).

The road cross-section (median, sidewalk, curb) is design data: it is what the
corridor is meant to look like, and the simulated network has no lane, link or
attribute that represents it, so it is not compiled. Compile it into lanes and
the network would claim kerbside space the traffic never uses.
"""
import hashlib
import json
import math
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

#: Bike facility classes of a bicycle lane: `painted`, `buffered`, `separated`.
BIKE_FACILITIES = ("painted", "buffered", "separated")
#: Median types of the road cross-section.
MEDIAN_TYPES = ("painted", "raised")
#: Facilities whose buffer is part of the space the cyclist occupies.
BUFFERED_FACILITIES = ("buffered", "separated")


#: Lane movement name -> the turns a lane may make. `road.lane_movements` lists one name per
#: lane of an approach edge, index 0 = rightmost lane (SUMO lane-index convention).
LANE_MOVEMENTS = {
    "through": ("through",),
    "left": ("left",),
    "right": ("right",),
    "left_through": ("left", "through"),
    "through_right": ("through", "right"),
    "all": ("left", "through", "right"),
}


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


#: Longest cycle a fixed-time plan may declare (MVP spec section 5).
MAX_CYCLE_S = 240.0

#: Headings within this angle are the same travel direction (a straight-through
#: movement); headings within `180 - this` of each other face each other (opposing
#: approaches).
HEADING_TOLERANCE_DEG = 30.0


def _heading(start, end):
    """Travel heading from one point to another in degrees (x east, y north)."""
    dx, dy = end["x"] - start["x"], end["y"] - start["y"]
    if dx == 0 and dy == 0:
        return None
    return math.degrees(math.atan2(dy, dx))


def _edge_heading(edge, at_end, node_positions):
    """Travel heading of an edge at its end (last segment) or start (first segment).

    A document that omits `geometry` falls back to the direction between its nodes, which
    is the same heading for a two-node edge.
    """
    geometry = edge.get("geometry")
    pair = None
    if isinstance(geometry, list):
        points = [point for point in geometry if isinstance(point, dict)]
        pair = points[-2:] if at_end else points[:2]
        pair = pair if len(pair) == 2 and all(_is_number(point.get(axis))
                                              for point in pair for axis in ("x", "y")) else None
    if pair:
        return _heading(pair[0], pair[1])
    start = node_positions.get(edge.get("from_node"))
    end = node_positions.get(edge.get("to_node"))
    return None if start is None or end is None else _heading(start, end)


def _approach_heading(edge_by_id, edge_id, node_positions):
    edge = edge_by_id.get(edge_id)
    return None if edge is None else _edge_heading(edge, True, node_positions)


def _heading_gap(first, second):
    """Angle between two headings in degrees, in [0, 180]."""
    gap = abs(first - second) % 360.0
    return 360.0 - gap if gap > 180.0 else gap


def _green_conflict(first, second, edge_by_id, node_positions):
    """The conservative conflict rule for two movements that are green in one phase.

    Only which edges meet the plan's node is known, not lane-level turn permissions, so
    anything that shares an approach or an exit is treated as a physical conflict:
    - two movements leaving the same approach towards different exits;
    - two movements entering the same exit from different approaches;
    - two opposing left turns (their approaches face each other).
    Straight-through movements on different approaches, and a movement against its
    reverse, do not conflict.
    """
    if first.get("from_edge") == second.get("from_edge") \
            and first.get("to_edge") != second.get("to_edge"):
        return "conflicts with another green movement leaving the same approach"
    if first.get("to_edge") == second.get("to_edge") \
            and first.get("from_edge") != second.get("from_edge"):
        return "conflicts with another green movement entering the same exit"
    if first.get("turn") == "left" and second.get("turn") == "left":
        approach = _approach_heading(edge_by_id, first.get("from_edge"), node_positions)
        opposing = _approach_heading(edge_by_id, second.get("from_edge"), node_positions)
        if approach is not None and opposing is not None \
                and _heading_gap(approach, opposing) >= 180.0 - HEADING_TOLERANCE_DEG:
            return "conflicts with an opposing left turn that is also green"
    return None


def _through_pairs(plan, edge_by_id, node_positions):
    """Straight-through movements the network around the plan's node implies.

    An inbound edge is paired with an outbound edge whose travel headings differ by at
    most `HEADING_TOLERANCE_DEG`, without the U-turn back along the approach. Left and
    right turns are not inferred: the scenario carries no lane-level turn permissions, so
    treating every pair of edges meeting at the node as a movement would reject normal
    plans. Returns None when the geometry cannot be derived (no inbound or no outbound
    edge), so coverage is skipped instead of guessed.
    """
    node_id = plan.get("node_id")
    inbound = sorted((edge for edge in edge_by_id.values() if edge.get("to_node") == node_id),
                     key=lambda edge: edge.get("id"))
    outbound = sorted((edge for edge in edge_by_id.values() if edge.get("from_node") == node_id),
                      key=lambda edge: edge.get("id"))
    if not inbound or not outbound:
        return None
    pairs = []
    for approach_edge in inbound:
        approach = _edge_heading(approach_edge, True, node_positions)
        if approach is None:
            continue
        for exit_edge in outbound:
            if exit_edge is approach_edge \
                    or exit_edge.get("to_node") == approach_edge.get("from_node"):
                continue
            exit_heading = _edge_heading(exit_edge, False, node_positions)
            if exit_heading is not None \
                    and _heading_gap(approach, exit_heading) <= HEADING_TOLERANCE_DEG:
                pairs.append((approach_edge.get("id"), exit_edge.get("id")))
    return pairs


def _signal_plan_issues(plan, path, node_positions, edges, issue):
    """Signal-plan semantics from MVP spec section 5: duplicate greens, green movements
    that conflict in one phase, movements the plan never covers, and phase sanity."""
    phases = plan.get("phases")
    if not isinstance(phases, list):
        return
    edge_by_id = {}
    for edge in edges:
        if isinstance(edge, dict) and isinstance(edge.get("id"), str):
            edge_by_id[edge["id"]] = edge
    declares_movements = any(
        isinstance(phase, dict) and isinstance(phase.get("movements"), list) and phase["movements"]
        for phase in phases)
    first_green = {}
    green_pairs = set()
    for phase_index, phase in enumerate(phases):
        if not isinstance(phase, dict):
            continue
        phase_path = "%s.phases[%d]" % (path, phase_index)
        duration = phase.get("duration_s")
        if isinstance(duration, float) and not math.isfinite(duration):
            issue(phase_path + ".duration_s", "must be finite")
            if duration <= 0:
                issue(phase_path + ".duration_s", "must be greater than zero")
        elif not _is_number(duration) or duration <= 0:
            issue(phase_path + ".duration_s", "must be greater than zero")
        movements = phase.get("movements") if isinstance(phase.get("movements"), list) else []
        # The model has no phase-level indication, so a phase is "green" only by name: a
        # movement-less phase whose name says green controls nothing it announces.
        name = phase.get("name")
        if declares_movements and not movements and isinstance(name, str) \
                and "green" in name.lower():
            issue(phase_path + ".movements", "a green phase must list the movements it controls")
        greens = [(index, movement) for index, movement in enumerate(movements)
                  if isinstance(movement, dict) and movement.get("indication") == "green"
                  and isinstance(movement.get("from_edge"), str)
                  and isinstance(movement.get("to_edge"), str)]
        for index, movement in greens:
            key = (movement.get("from_edge"), movement.get("to_edge"), movement.get("turn"))
            if key in first_green and first_green[key] != phase_index:
                issue("%s.movements[%d]" % (phase_path, index),
                      "is already green in phases[%d] of this plan" % first_green[key])
            else:
                first_green.setdefault(key, phase_index)
            green_pairs.add((movement.get("from_edge"), movement.get("to_edge")))
        for position, (_, movement) in enumerate(greens):
            for index, other in greens[position + 1:]:
                message = _green_conflict(movement, other, edge_by_id, node_positions)
                if message:
                    issue("%s.movements[%d]" % (phase_path, index), message)
    # A plan that lists no movements gets its programs from the compiler (the OSM import
    # emits empty green/clearance phases), so its coverage cannot be judged here.
    if declares_movements:
        pairs = _through_pairs(plan, edge_by_id, node_positions)
        if pairs is not None:
            uncovered = ["'%s' -> '%s'" % pair for pair in pairs if pair not in green_pairs]
            if uncovered:
                issue(path + ".phases",
                      "no phase gives a green indication to the through movement %s"
                      % ", ".join(uncovered))
    durations = [phase.get("duration_s") for phase in phases if isinstance(phase, dict)]
    if durations and all(_is_number(duration) or
                         (isinstance(duration, float) and duration != duration)
                         for duration in durations):
        if not all(map(math.isfinite, durations)):
            issue(path + ".phases", "cycle length must be finite")
        elif sum(durations) > MAX_CYCLE_S:
            issue(path + ".phases", "cycle length must not exceed %g s" % MAX_CYCLE_S)


def _lane_movement_issues(document):
    """Issues of the optional `road.lane_movements` map (edge id -> one movement per lane)."""
    road = document.get("road")
    movements = road.get("lane_movements") if isinstance(road, dict) else None
    if movements is None:
        return []
    if not isinstance(movements, dict):
        return [{"path": "road.lane_movements", "message": "must be an object"}]
    found = []
    edges = road.get("edges")
    lane_counts = {}
    if isinstance(edges, list):
        for edge in edges:
            if isinstance(edge, dict) and isinstance(edge.get("lanes"), list):
                lane_counts[edge.get("id")] = len(edge["lanes"])
    for edge_id, names in movements.items():
        path = "road.lane_movements.%s" % edge_id
        if edge_id not in lane_counts:
            found.append({"path": path, "message": "must name an edge of the road"})
        if not isinstance(names, list):
            found.append({"path": path, "message": "must be a list with one movement per lane"})
            continue
        if edge_id in lane_counts and len(names) != lane_counts[edge_id]:
            found.append({"path": path, "message": "must have one movement per lane (%d)"
                          % lane_counts[edge_id]})
        for index, name in enumerate(names):
            if not isinstance(name, str) or name not in LANE_MOVEMENTS:
                found.append({"path": "%s[%d]" % (path, index),
                              "message": "must be one of %s" % ", ".join(LANE_MOVEMENTS)})
    return found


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

    def bike_facility(lane, path):
        """Bike facility class and buffer: only a bicycle lane carries either."""
        facility = lane.get("facility")
        buffer = lane.get("buffer_width_m")
        if facility is not None and facility not in BIKE_FACILITIES:
            issue(path + ".facility", "must be one of %s" % ", ".join(BIKE_FACILITIES))
        if lane.get("use") != "bicycle":
            if facility is not None:
                issue(path + ".facility", "is only set on a bicycle lane")
            if buffer is not None:
                issue(path + ".buffer_width_m", "is only set on a bicycle lane")
            return
        if buffer is not None:
            positive(path + ".buffer_width_m", buffer)
            width = lane.get("width_m")
            if _is_number(width) and buffer > width:
                issue(path + ".buffer_width_m", "must not be wider than the lane it buffers")
        if facility == "buffered" and buffer is None:
            issue(path + ".buffer_width_m", "is required by a buffered bike lane")
        if facility == "painted" and buffer is not None:
            issue(path + ".buffer_width_m", "is not used by a painted bike lane")

    def cross_section_section(section, carriageway):
        """Median, sidewalk and curb of `road.cross_section`, same rules as the Rust model."""
        if not isinstance(section, dict):
            issue("road.cross_section", "must be an object")
            return
        median = section.get("median")
        if median is not None:
            if not isinstance(median, dict):
                issue("road.cross_section.median", "must be an object")
            else:
                if median.get("type") not in MEDIAN_TYPES:
                    issue("road.cross_section.median.type",
                          "must be one of %s" % ", ".join(MEDIAN_TYPES))
                width = median.get("width_m")
                positive("road.cross_section.median.width_m", width)
                # The median sits between the two directions of the carriageway.
                if _is_number(width) and width > carriageway / 2.0:
                    issue("road.cross_section.median.width_m",
                          "must not exceed half the carriageway width")
        sidewalk = section.get("sidewalk")
        if sidewalk is not None:
            if not isinstance(sidewalk, dict):
                issue("road.cross_section.sidewalk", "must be an object")
            else:
                for side in ("left", "right"):
                    present = sidewalk.get(side + "_present")
                    path = "road.cross_section.sidewalk.%s_width_m" % side
                    if not isinstance(present, bool):
                        issue("road.cross_section.sidewalk.%s_present" % side,
                              "must be true or false")
                    width = sidewalk.get(side + "_width_m")
                    if width is None:
                        continue
                    if present is False:
                        issue(path, "must not be set when the sidewalk is not present")
                    else:
                        positive(path, width)
        curb = section.get("curb")
        if curb is not None:
            if not isinstance(curb, dict):
                issue("road.cross_section.curb", "must be an object")
            else:
                present = curb.get("present")
                path = "road.cross_section.curb.height_m"
                if not isinstance(present, bool):
                    issue("road.cross_section.curb.present", "must be true or false")
                height = curb.get("height_m")
                if height is not None:
                    if present is False:
                        issue(path, "must not be set when the curb is not present")
                    else:
                        positive(path, height)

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
    node_positions = {}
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
        else:
            if "z" in position and position["z"] is not None and not _is_number(position["z"]):
                issue(path + ".position.z", "must be a number")
            if node.get("id") in node_ids:
                node_positions[node["id"]] = {"x": position["x"], "y": position["y"]}
    edge_ids = set()
    if not isinstance(edges, list) or not edges:
        issue("road.edges", "must be a non-empty list")
        edges = []
    carriageway = 0.0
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
        widths = [lane.get("width_m") for lane in lanes if isinstance(lane, dict)]
        if widths and all(_is_number(width) for width in widths):
            carriageway = max(carriageway, sum(widths))
        for lane_index, lane in enumerate(lanes):
            lane_path = "%s.lanes[%d]" % (path, lane_index)
            if not isinstance(lane, dict):
                issue(lane_path, "must be an object")
                continue
            positive(lane_path + ".width_m", lane.get("width_m"))
            bike_facility(lane, lane_path)

    if isinstance(road, dict) and road.get("cross_section") is not None:
        cross_section_section(road["cross_section"], carriageway)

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
        path = "signals.plans[%d]" % index
        if not isinstance(plan, dict):
            issue(path + ".node_id", "must name a node in road.nodes")
            continue
        if plan.get("node_id") not in node_ids:
            issue(path + ".node_id", "must name a node in road.nodes")
        _signal_plan_issues(plan, path, node_positions,
                            edges if isinstance(edges, list) else [], issue)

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
    issues.extend(_lane_movement_issues(document))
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


def lane_width(lane):
    """The width netconvert gets: a buffered or separated bicycle lane carries its buffer.

    The buffer is part of the space a cyclist occupies, so SUMO sees one lane
    wide enough for both. A painted bicycle lane keeps its marked width.
    """
    width = float(lane["width_m"])
    if lane.get("use") == "bicycle" and lane.get("facility") in BUFFERED_FACILITIES:
        width += float(lane.get("buffer_width_m") or 0.0)
    return width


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
            # The cross-section (median, sidewalk, curb) is design data with no
            # SUMO counterpart, so only the lane width is written here.
            lines.append('    <lane index="%d" width="%s"%s/>'
                         % (index, num(lane_width(lane)), ' allow="%s"' % allow if allow else ""))
        lines.append("  </edge>")
    lines.append("</edges>")
    return "\n".join(lines) + "\n"


def _turn_targets(edge, scenario):
    """Outgoing edges at the end of an approach edge, grouped by turn: {turn: [edge, ...]}.

    The turn is the heading change from the approach's last segment to the target's first
    segment (x east, y north, so a positive change is a left turn). A target that returns
    to the approach's own from-node, or turns back by 150 degrees or more, is a U-turn
    and is not a movement a lane can be assigned.
    """
    nodes = {node["id"]: node["position"] for node in scenario["road"]["nodes"]}
    incoming = _edge_heading(edge, True, nodes)
    targets = {"left": [], "through": [], "right": []}
    for other in scenario["road"]["edges"]:
        if other["from_node"] != edge["to_node"] or other["to_node"] == edge["from_node"]:
            continue
        outgoing = _edge_heading(other, False, nodes)
        if incoming is None or outgoing is None:
            continue
        change = (outgoing - incoming + 180.0) % 360.0 - 180.0
        if abs(change) <= HEADING_TOLERANCE_DEG:
            targets["through"].append(other)
        elif HEADING_TOLERANCE_DEG < change < 180.0 - HEADING_TOLERANCE_DEG:
            targets["left"].append(other)
        elif -(180.0 - HEADING_TOLERANCE_DEG) < change < -HEADING_TOLERANCE_DEG:
            targets["right"].append(other)
    return targets


def connections_xml(scenario):
    """Explicit `<connection>` entries for `road.lane_movements`, or None when there are none.

    Lane index 0 is the rightmost lane. Every lane of a listed approach gets one connection
    per target edge of each turn it allows; netconvert then builds no other connection from
    that edge. Target lane: a left turn takes the target's leftmost lane, a right turn its
    rightmost, a through movement the same lane index (clamped to the target's lanes).
    A turn with no target edge at this node is skipped; a lane left with no connection at
    all would strand its vehicles, so that is a CompileError.
    """
    movements = scenario["road"].get("lane_movements")
    if not movements:
        return None
    problems = _lane_movement_issues(scenario)
    if problems:
        raise CompileError("lane_movements: %s %s" % (problems[0]["path"], problems[0]["message"]))
    lines = ['<?xml version="1.0" encoding="UTF-8"?>', "<connections>"]
    # determinism: edges in document order, targets in document order.
    for edge in scenario["road"]["edges"]:
        names = movements.get(edge["id"])
        if names is None:
            continue
        targets = _turn_targets(edge, scenario)
        for lane_index, name in enumerate(names):
            written = 0
            for turn in LANE_MOVEMENTS[name]:
                for target in targets[turn]:
                    count = len(target["lanes"])
                    if turn == "left":
                        to_lane = count - 1
                    elif turn == "right":
                        to_lane = 0
                    else:
                        to_lane = min(lane_index, count - 1)
                    lines.append('  <connection from="%s" to="%s" fromLane="%d" toLane="%d"/>'
                                 % (edge["id"], target["id"], lane_index, to_lane))
                    written += 1
            if written == 0:
                raise CompileError("lane %d of edge '%s' is '%s' but no edge allows that movement"
                                   % (lane_index, edge["id"], name))
    lines.append("</connections>")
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
    command = [netconvert_bin, "--node-files", node_path, "--edge-files", edge_path,
               "--output-file", net_path]
    connections = connections_xml(scenario)
    if connections is not None:
        connection_path = os.path.join(out_dir, "connections.con.xml")
        write_file(connection_path, connections)
        command += ["--connection-files", connection_path]
    run_tool(command)
    if not os.path.exists(net_path):
        raise CompileError("netconvert wrote no network to %s" % net_path)
    return net_path


def compile_scenario(scenario, netconvert_bin, out_dir):
    """Compile a scenario document into a network and routes file."""
    net_path = compile_network(scenario, netconvert_bin, out_dir)
    route_path = os.path.join(out_dir, "routes.rou.xml")
    write_file(route_path, routes_xml(scenario))
    return {"net": net_path, "routes": route_path}
