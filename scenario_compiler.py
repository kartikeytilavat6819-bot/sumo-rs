"""Scenario compiler: versioned cross-section/demand/signal/bus scenario -> SUMO XML.

Turns a versioned scenario document (the P10 scenario model) into the four SUMO
input files netconvert/sumo consume:

    <name>.nod.xml   nodes
    <name>.edg.xml   edges with cross-section lanes
    <name>.rou.xml   vehicle types, routes, demand
    <name>.add.xml   additional file (bus stops, traffic-light logics, detectors)

and then runs the Rust netconvert binary to build <name>.net.xml.

Covers general, bus, bicycle, shoulder, sidewalk, median, stop lines (via
signalised junctions) and bus stops. Deterministic seed is forwarded to
netconvert via --seed.

This module deliberately does not modify SUMO core.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
from pathlib import Path
from typing import Any, Dict, Iterable, List, Optional, Union

SCENARIO_SCHEMA_VERSION = 1

LaneUseMap = {
    "general": "",
    "bus": "bus",
    "bicycle": "bicycle",
    "bike": "bicycle",
    "parking": "passenger",
    "shoulder": "emergency",
    "sidewalk": "pedestrian",
    "median": None,  # non-drivable
    "stop_line": None,
}


def _load_scenario(scenario: Union[str, Path, Dict[str, Any]]) -> Dict[str, Any]:
    if isinstance(scenario, (str, Path)):
        path = Path(scenario)
        text = path.read_text(encoding="utf-8")
        data = json.loads(text)
    elif isinstance(scenario, dict):
        data = scenario
    else:
        raise TypeError("scenario must be a path or dict")
    if not isinstance(data, dict):
        raise ValueError("scenario must be a JSON object")
    return data


def _esc(value: Any) -> str:
    return (
        str(value)
        .replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace('"', "&quot;")
    )


def _node_type(node: Dict[str, Any], scenario: Dict[str, Any]) -> str:
    node_id = node.get("id")
    for plan in scenario.get("signals", {}).get("plans", []) or []:
        if plan.get("node_id") == node_id:
            return "traffic_light"
    return "priority"


def _lane_allow(use: str) -> Optional[str]:
    key = (use or "general").lower()
    if key in LaneUseMap:
        return LaneUseMap[key]
    return None


def _edge_length(edge: Dict[str, Any]) -> float:
    geom = edge.get("geometry") or []
    total = 0.0
    for i in range(len(geom) - 1):
        dx = geom[i + 1]["x"] - geom[i]["x"]
        dy = geom[i + 1]["y"] - geom[i]["y"]
        total += (dx * dx + dy * dy) ** 0.5
    if total <= 0:
        # fall back to straight-line between endpoints is not available; use 100
        return 100.0
    return total


def generate_nod_xml(scenario: Dict[str, Any], path: Union[str, Path]) -> Path:
    scenario = _load_scenario(scenario) if not isinstance(scenario, dict) else scenario
    lines = ['<?xml version="1.0" encoding="UTF-8"?>', "<nodes>"]
    for node in scenario.get("road", {}).get("nodes", []) or []:
        nid = _esc(node["id"])
        pos = node.get("position", {})
        x = pos.get("x", 0.0)
        y = pos.get("y", 0.0)
        z = pos.get("z", 0.0)
        ntype = _node_type(node, scenario)
        lines.append(
            f'    <node id="{nid}" x="{x}" y="{y}" z="{z}" type="{ntype}"/>'
        )
    lines.append("</nodes>")
    out = Path(path)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return out


def generate_edg_xml(scenario: Dict[str, Any], path: Union[str, Path]) -> Path:
    scenario = _load_scenario(scenario) if not isinstance(scenario, dict) else scenario
    lines = ['<?xml version="1.0" encoding="UTF-8"?>', "<edges>"]
    for edge in scenario.get("road", {}).get("edges", []) or []:
        eid = _esc(edge["id"])
        frm = _esc(edge["from_node"])
        to = _esc(edge["to_node"])
        speed = edge.get("speed_limit_mps", 13.89)
        lanes = edge.get("lanes", []) or []
        # geometry shape
        geom = edge.get("geometry", []) or []
        shape_attr = ""
        if len(geom) >= 2:
            shape_attr = ' shape="' + " ".join(f'{p["x"]},{p["y"]}' for p in geom) + '"'
        lines.append(f'    <edge id="{eid}" from="{frm}" to="{to}" numLanes="{len(lanes)}" speed="{speed}"{shape_attr}>')
        for idx, lane in enumerate(lanes):
            width = lane.get("width_m", 3.5)
            use = lane.get("use", "general")
            if isinstance(use, dict):
                use = use.get("use", "general")
            # lane use may be enum-like string
            use_str = str(use).lower()
            allow = _lane_allow(use_str)
            attrs = '    <lane index="%d" speed="%s" width="%s"' % (idx, speed, width)
            if allow is None:
                attrs += ' disallow="all"'
            elif allow != "":
                attrs += ' allow="%s"' % allow
            attrs += "/>"
            lines.append("        " + attrs.strip())
        lines.append("    </edge>")
    lines.append("</edges>")
    out = Path(path)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return out


def _vtype_id(vt: str) -> str:
    m = {
        "passenger": "passenger",
        "truck": "truck",
        "bus": "bus",
        "bicycle": "bike",
    }
    return m.get(vt.lower(), vt.lower())


def _vtype_defs() -> str:
    return (
        '    <vType id="passenger" vClass="passenger" maxSpeed="50" accel="2.6" decel="4.5" length="4.5" width="1.8"/>\n'
        '    <vType id="truck" vClass="truck" maxSpeed="40" accel="1.5" decel="3.0" length="10" width="2.5"/>\n'
        '    <vType id="bus" vClass="bus" maxSpeed="40" accel="1.2" decel="3.0" length="12" width="2.5"/>\n'
        '    <vType id="bike" vClass="bicycle" maxSpeed="20" accel="1.0" decel="2.0" length="1.8" width="0.7"/>'
    )


def generate_rou_xml(scenario: Dict[str, Any], path: Union[str, Path]) -> Path:
    scenario = _load_scenario(scenario) if not isinstance(scenario, dict) else scenario
    lines = ['<?xml version="1.0" encoding="UTF-8"?>', "<routes>"]
    lines.append(_vtype_defs())
    # routes from edges connectivity: build simple routes per demand flow
    # map edge id -> edge
    edges = {e["id"]: e for e in scenario.get("road", {}).get("edges", []) or []}
    # transit lines routes
    for line in scenario.get("transit", {}).get("lines", []) or []:
        rid = _esc(line["id"] + "_route")
        edges_list = " ".join(_esc(e) for e in line.get("route_edge_ids", []) or [])
        lines.append(f'    <route id="{rid}" edges="{edges_list}"/>')
    # demand flows
    for flow in scenario.get("demand", {}).get("flows", []) or []:
        fid = _esc(flow["id"])
        vtype = _vtype_id(flow.get("vehicle_type", "passenger"))
        origin = flow["origin_edge"]
        dest = flow["destination_edge"]
        # route edges
        if origin == dest:
            route_edges = origin
        else:
            route_edges = f"{origin} {dest}"
        rid = _esc(fid + "_route")
        lines.append(f'    <route id="{rid}" edges="{route_edges}"/>')
        count = int(flow.get("count", 1))
        start = float(flow.get("start_s", 0.0))
        interval = float(flow.get("interval_s", 1.0))
        for i in range(count):
            depart = start + i * interval
            vid = _esc(f"{fid}_{i}")
            lines.append(
                f'    <vehicle id="{vid}" type="{vtype}" route="{rid}" depart="{depart}"/>'
            )
    # transit line vehicles (one per stop visit? just one vehicle per line)
    for line in scenario.get("transit", {}).get("lines", []) or []:
        lid = _esc(line["id"])
        rid = _esc(line["id"] + "_route")
        # schedule a single vehicle at time 0
        lines.append(f'    <vehicle id="{lid}_veh" type="bus" route="{rid}" depart="0"/>')
    lines.append("</routes>")
    out = Path(path)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return out


def generate_add_xml(scenario: Dict[str, Any], path: Union[str, Path]) -> Path:
    scenario = _load_scenario(scenario) if not isinstance(scenario, dict) else scenario
    lines = ['<?xml version="1.0" encoding="UTF-8"?>', "<additional>"]
    # bus stops
    stops = {s["id"]: s for s in scenario.get("transit", {}).get("stops", []) or []}
    # map edge -> bus lane index
    edge_bus_lane = {}
    for edge in scenario.get("road", {}).get("edges", []) or []:
        for idx, lane in enumerate(edge.get("lanes", []) or []):
            use = str(lane.get("use", "general")).lower()
            if use == "bus" and edge["id"] not in edge_bus_lane:
                edge_bus_lane[edge["id"]] = idx
    for stop in scenario.get("transit", {}).get("stops", []) or []:
        sid = _esc(stop["id"])
        edge_id = stop["edge_id"]
        lane_idx = edge_bus_lane.get(edge_id, 0)
        lane_id = f'{edge_id}_{lane_idx}'
        pos = stop.get("position_m", 0.0)
        length = stop.get("length_m", 15.0)
        end = pos + length
        lines.append(
            f'    <busStop id="{sid}" name="{_esc(stop.get("name", sid))}" lane="{_esc(lane_id)}" startPos="{pos}" endPos="{end}"/>'
        )
    # traffic light logics from signals
    for plan in scenario.get("signals", {}).get("plans", []) or []:
        pid = _esc(plan.get("id", plan.get("node_id")))
        node_id = _esc(plan.get("node_id"))
        offset = plan.get("offset_s", 0.0)
        lines.append(
            f'    <tlLogic id="{node_id}" type="static" programID="0" offset="{offset}">'
        )
        for phase in plan.get("phases", []) or []:
            dur = phase.get("duration_s", 1.0)
            # build state string: G for green movements, r otherwise; pad to 12
            state_chars = []
            movements = phase.get("movements", []) or []
            greens = sum(1 for m in movements if str(m.get("indication", "")).lower() == "green")
            # simple: G for each movement then r
            state = "G" * max(1, greens) + "r" * max(1, 12 - greens)
            state = state[:12].ljust(12, "r")
            lines.append(f'        <phase duration="{dur}" state="{state}"/>')
        lines.append("    </tlLogic>")
    # detectors for metrics: induction loops at each edge start? Add a couple laneAreaDetectors
    for edge in scenario.get("road", {}).get("edges", []) or []:
        eid = _esc(edge["id"])
        for idx, lane in enumerate(edge.get("lanes", []) or []):
            lid = f'{eid}_{idx}'
            lines.append(
                f'    <laneAreaDetector id="det_{_esc(lid)}" lane="{_esc(lid)}" pos="0" length="{min(50.0, _edge_length(edge))}" freq="60" file="detectors.xml"/>'
            )
    lines.append("</additional>")
    out = Path(path)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return out


def _find_netconvert(explicit: Optional[str] = None) -> str:
    if explicit:
        return explicit
    env = os.environ.get("NETCONVERT_BINARY") or os.environ.get("NETCONVERT")
    if env and Path(env).exists():
        return env
    # common locations
    candidates = [
        "C:/Users/karti/sumo-rs/target/debug/netconvert.exe",
        "C:/Users/karti/sumo-rs-target/debug/netconvert.exe",
        "/usr/bin/netconvert",
        "netconvert",
    ]
    for c in candidates:
        if c == "netconvert":
            if shutil.which("netconvert"):
                return "netconvert"
            continue
        if Path(c).exists():
            return c
    # shutil which
    w = shutil.which("netconvert")
    if w:
        return w
    raise FileNotFoundError("netconvert binary not found; set NETCONVERT_BINARY")


def run_netconvert(
    output_dir: Union[str, Path],
    stem: str,
    netconvert_binary: Optional[str] = None,
    seed: Optional[int] = None,
    extra_args: Optional[List[str]] = None,
) -> subprocess.CompletedProcess:
    output_dir = Path(output_dir)
    nod = output_dir / f"{stem}.nod.xml"
    edg = output_dir / f"{stem}.edg.xml"
    out_net = output_dir / f"{stem}.net.xml"
    binary = _find_netconvert(netconvert_binary)
    cmd = [binary, "-n", str(nod), "-e", str(edg), "-o", str(out_net)]
    # tllogic file if exists
    tll = output_dir / f"{stem}.tll.xml"
    if tll.exists():
        cmd += ["-i", str(tll)]
    # ptstops
    pts = output_dir / f"{stem}.ptstop.xml"
    if pts.exists():
        cmd += ["--ptstop-files", str(pts)]
    if seed is not None:
        cmd += ["--seed", str(seed)]
    if extra_args:
        cmd += list(extra_args)
    # deterministic-ish
    cmd += ["--tls.guess", "true"]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    return proc


def compile_scenario(
    scenario: Union[str, Path, Dict[str, Any]],
    output_dir: Union[str, Path],
    stem: Optional[str] = None,
    netconvert_binary: Optional[str] = None,
    seed: Optional[int] = None,
    run: bool = True,
) -> Dict[str, Any]:
    scenario = _load_scenario(scenario)
    output_dir = Path(output_dir)
    output_dir.mkdir(parents=True, exist_ok=True)
    if stem is None:
        stem = scenario.get("id") or "scenario"
    # sanitize stem
    stem = "".join(c if c.isalnum() or c in "-_" else "_" for c in str(stem))
    if seed is None:
        seed = scenario.get("simulation", {}).get("random_seed", None)
    nod_path = generate_nod_xml(scenario, output_dir / f"{stem}.nod.xml")
    edg_path = generate_edg_xml(scenario, output_dir / f"{stem}.edg.xml")
    rou_path = generate_rou_xml(scenario, output_dir / f"{stem}.rou.xml")
    add_path = generate_add_xml(scenario, output_dir / f"{stem}.add.xml")
    result: Dict[str, Any] = {
        "nod": str(nod_path),
        "edg": str(edg_path),
        "rou": str(rou_path),
        "add": str(add_path),
        "stem": stem,
        "output_dir": str(output_dir),
    }
    if run:
        proc = run_netconvert(output_dir, stem, netconvert_binary, seed)
        result["netconvert_returncode"] = proc.returncode
        result["netconvert_stdout"] = proc.stdout
        result["netconvert_stderr"] = proc.stderr
        result["net"] = str(output_dir / f"{stem}.net.xml")
    return result


# Aliases for flexible discovery
compile = compile_scenario
build = compile_scenario
convert = compile_scenario
run = compile_scenario


class ScenarioCompiler:
    def __init__(self, netconvert_binary: Optional[str] = None, seed: Optional[int] = None):
        self.netconvert_binary = netconvert_binary
        self.seed = seed

    def compile(self, scenario, output_dir, stem=None, run=True):
        return compile_scenario(scenario, output_dir, stem=stem, netconvert_binary=self.netconvert_binary, seed=self.seed, run=run)

    def generate_nod_xml(self, scenario, path):
        return generate_nod_xml(scenario, path)

    def generate_edg_xml(self, scenario, path):
        return generate_edg_xml(scenario, path)

    def generate_rou_xml(self, scenario, path):
        return generate_rou_xml(scenario, path)

    def generate_add_xml(self, scenario, path):
        return generate_add_xml(scenario, path)


def main(argv=None):
    import argparse

    parser = argparse.ArgumentParser(description="Compile a scenario JSON into SUMO XML and run netconvert")
    parser.add_argument("scenario", help="path to scenario JSON")
    parser.add_argument("-o", "--output-dir", default=".", help="output directory")
    parser.add_argument("--stem", default=None, help="output stem")
    parser.add_argument("--netconvert", default=None, help="path to netconvert binary")
    parser.add_argument("--seed", type=int, default=None, help="deterministic seed")
    parser.add_argument("--no-run", action="store_true", help="do not run netconvert")
    args = parser.parse_args(argv)
    res = compile_scenario(
        args.scenario,
        args.output_dir,
        stem=args.stem,
        netconvert_binary=args.netconvert,
        seed=args.seed,
        run=not args.no_run,
    )
    print(json.dumps(res, indent=2))
    return 0 if res.get("netconvert_returncode", 0) == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
