"""Shared pieces for the product-path tests: OSM fixture -> netconvert -> sumo -> frame.

These are integration tests: they run the real Rust `netconvert` and `sumo`
binaries, never a mock. The binary is taken from the first of

1. `NETCONVERT_BIN` / `SUMO_BIN` (absolute, or relative to the repo root), then
2. `<repo>/target/debug/<tool>` and `<repo>/target/release/<tool>`.

A worktree that shares one `CARGO_TARGET_DIR` therefore needs the env vars set;
see tests/product/README.md.
"""

import os
import re
import shutil
import subprocess
import xml.etree.ElementTree as ET
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
FIXTURES = HERE / "fixtures"

TIMEOUT_S = 900

# The product path under test: a synthetic MA intersection imported by netconvert.
NETCONVERT_ARGS = [
    "--osm-files", "intersection.osm",
    "--simple-projection",
    "--tls.default-type", "static",
    "-o", "net.xml",
]
SIM_END_S = 300

# Snapshot v1 as published by crates/sumo_api (kept in sync by
# tests/product/test_frontend_frame_contract.py, which reads the Rust constant).
SNAPSHOT_VERSION = 1
SNAPSHOT_KEYS = {"schemaVersion", "simTimeMs", "vehicles", "trafficLights"}
VEHICLE_KEYS = {
    "id", "typeId", "x", "y", "angleDeg", "speedMps",
    "roadId", "laneId", "lanePositionM",
}
TRAFFIC_LIGHT_KEYS = {"id", "phaseIndex", "phaseName", "state"}


def _binary(tool, env_var):
    override = os.environ.get(env_var)
    if override:
        path = Path(override)
        if not path.is_absolute():
            path = ROOT / path
        if not path.is_file():
            raise AssertionError(f"{env_var}={override} is not a file")
        return str(path)
    exe = tool + (".exe" if os.name == "nt" else "")
    for profile in ("debug", "release"):
        path = ROOT / "target" / profile / exe
        if path.is_file():
            return str(path)
    raise AssertionError(
        f"no {tool} binary under {ROOT / 'target'}; run `cargo build -p sumo -p netconvert` "
        f"or set {env_var}"
    )


def netconvert_bin():
    return _binary("netconvert", "NETCONVERT_BIN")


def sumo_bin():
    return _binary("sumo", "SUMO_BIN")


def run(binary_path, args, work):
    """Run one tool in `work`, raising with its last output when it fails."""
    try:
        proc = subprocess.run(
            [binary_path, *args], cwd=work, capture_output=True, text=True, timeout=TIMEOUT_S
        )
    except subprocess.TimeoutExpired:
        raise AssertionError(f"{Path(binary_path).name} timed out after {TIMEOUT_S}s")
    if proc.returncode != 0:
        detail = (proc.stderr or proc.stdout).strip()[-800:]
        raise AssertionError(f"{Path(binary_path).name} exited {proc.returncode}: {detail}")
    return proc


def build_net(work):
    """Copy the OSM fixture into `work` and netconvert it to `work/net.xml`."""
    shutil.copy(FIXTURES / "intersection.osm", work / "intersection.osm")
    run(netconvert_bin(), NETCONVERT_ARGS, work)
    net = work / "net.xml"
    if not net.is_file():
        raise AssertionError("netconvert reported success but wrote no net.xml")
    return net


def run_simulation(work, seed, tag="run"):
    """Run sumo on `work/net.xml`; returns {tripinfo, fcd, statistic} -> Path."""
    if not (work / "net.xml").is_file():
        raise AssertionError("run_simulation needs work/net.xml (call build_net first)")
    shutil.copy(FIXTURES / "intersection.rou.xml", work / "intersection.rou.xml")
    outputs = {
        "tripinfo": f"{tag}-tripinfo.xml",
        "fcd": f"{tag}-fcd.xml",
        "statistic": f"{tag}-statistic.xml",
    }
    args = [
        "-n", "net.xml",
        "-r", "intersection.rou.xml",
        "--seed", str(seed),
        "--end", str(SIM_END_S),
        "--no-step-log",
        "--tripinfo-output", outputs["tripinfo"],
        "--fcd-output", outputs["fcd"],
        "--statistic-output", outputs["statistic"],
    ]
    run(sumo_bin(), args, work)
    return {name: work / fname for name, fname in outputs.items()}


def without_comments(text):
    """Drop XML comments: SUMO stamps the wall clock and output paths into them."""
    return re.sub(r"<!--.*?-->", "", text, flags=re.S)


def without_performance(text):
    """Drop <performance>: wall-clock counters are not part of a run's results."""
    return re.sub(r"\s*<performance [^>]*/>", "", text)


def strip_generated(text):
    return without_performance(without_comments(text))


def lane_lengths(net_path):
    return {
        lane.get("id"): float(lane.get("length", "0"))
        for lane in ET.parse(net_path).getroot().iter("lane")
    }


class NetInfo:
    """The net.xml facts a frame builder needs: lane lengths and signal programs."""

    def __init__(self, net_path):
        root = ET.parse(net_path).getroot()
        self.lane_length = lane_lengths(net_path)
        self.signal_programs = {}
        for logic in root.iter("tlLogic"):
            phases = [
                (float(phase.get("duration", "0")), phase.get("state", ""), phase.get("name", ""))
                for phase in logic.iter("phase")
            ]
            self.signal_programs[logic.get("id")] = phases

    def traffic_lights_at(self, sim_time_ms):
        """Project the static programs: a static plan is fully determined by net.xml."""
        lights = []
        for light_id, phases in self.signal_programs.items():
            cycle = sum(duration for duration, _, _ in phases)
            t = (sim_time_ms / 1000.0) % cycle if cycle > 0 else 0.0
            index, end = 0, 0.0
            for position, (duration, _, _) in enumerate(phases):
                end += duration
                index = position
                if t < end:
                    break
            _, state, name = phases[index]
            lights.append(
                {"id": light_id, "phaseIndex": index, "phaseName": name, "state": state}
            )
        return lights


def road_and_lane(lane_id):
    """SUMO lane ids are `<edge id>_<lane index>`; the edge id is the road id."""
    road, _, index = lane_id.rpartition("_")
    if not road or not index.isdigit():
        raise AssertionError(f"lane id {lane_id!r} is not <edge>_<index>")
    return road, int(index)


def frame_from_timestep(timestep, net):
    """One FCD <timestep> as a Snapshot v1 payload (the bridge's browser frame)."""
    sim_time_ms = int(round(float(timestep.get("time")) * 1000.0))
    vehicles = []
    for vehicle in timestep.iter("vehicle"):
        road, _ = road_and_lane(vehicle.get("lane"))
        vehicles.append(
            {
                "id": vehicle.get("id"),
                "typeId": vehicle.get("type", ""),
                "x": float(vehicle.get("x")),
                "y": float(vehicle.get("y")),
                "angleDeg": float(vehicle.get("angle")),
                "speedMps": float(vehicle.get("speed")),
                "roadId": road,
                "laneId": vehicle.get("lane"),
                "lanePositionM": float(vehicle.get("pos")),
            }
        )
    return {
        "schemaVersion": SNAPSHOT_VERSION,
        "simTimeMs": sim_time_ms,
        "vehicles": vehicles,
        "trafficLights": net.traffic_lights_at(sim_time_ms),
    }


def signal_color(symbol):
    """TraCI signal symbol -> the frontend's SignalColor union.

    The MVP UI has three colours; every other TraCI state (`u` off-blinking,
    `o` off, `s` stop, ...) is outside the frontend contract and must be mapped
    by the bridge before it reaches the browser.
    """
    if symbol in ("G", "g"):
        return "green"
    if symbol == "y":
        return "amber"
    if symbol == "r":
        return "red"
    raise AssertionError(f"signal symbol {symbol!r} has no frontend colour")


def validate_snapshot(frame, net):
    """Check a frame against the Snapshot v1 contract; raises AssertionError."""
    assert set(frame) == SNAPSHOT_KEYS, f"frame keys {sorted(frame)} != {sorted(SNAPSHOT_KEYS)}"
    assert frame["schemaVersion"] == SNAPSHOT_VERSION, frame["schemaVersion"]
    assert isinstance(frame["simTimeMs"], int) and frame["simTimeMs"] >= 0
    ids = set()
    for vehicle in frame["vehicles"]:
        assert set(vehicle) == VEHICLE_KEYS, f"vehicle keys {sorted(vehicle)}"
        assert vehicle["id"] not in ids, f"duplicate vehicle id {vehicle['id']}"
        ids.add(vehicle["id"])
        assert isinstance(vehicle["typeId"], str) and vehicle["typeId"], vehicle
        for field in ("x", "y", "angleDeg", "speedMps", "lanePositionM"):
            value = vehicle[field]
            assert isinstance(value, float) and value == value, f"{field}={value!r}"
            assert abs(value) != float("inf"), f"{field}={value!r}"
        assert vehicle["speedMps"] >= 0.0, vehicle
        road, _ = road_and_lane(vehicle["laneId"])
        assert vehicle["roadId"] == road, vehicle
        length = net.lane_length.get(vehicle["laneId"])
        assert length is not None, f"lane {vehicle['laneId']} not in net.xml"
        assert -1e-6 <= vehicle["lanePositionM"] <= length + 1e-6, (
            f"{vehicle['lanePositionM']} outside lane {vehicle['laneId']} (0..{length})"
        )
    for light in frame["trafficLights"]:
        assert set(light) == TRAFFIC_LIGHT_KEYS, f"traffic light keys {sorted(light)}"
        phases = net.signal_programs[light["id"]]
        assert 0 <= light["phaseIndex"] < len(phases), light
        state = phases[light["phaseIndex"]][1]
        assert light["state"] == state, "state must match the program phase"
        assert len(light["state"]) == len(state) and state, light
        for symbol in light["state"]:
            signal_color(symbol)  # raises when the UI cannot render it
