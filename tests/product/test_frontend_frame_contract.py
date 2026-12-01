"""Frontend frame contract: the bridge frame fills the model web/ already renders.

The bridge's Snapshot v1 JSON and the browser's `SignalColor`, `SignalState` and
`VehiclePose` in web/src/types.ts are two halves of one seam. This test fails
when either half moves: a renamed/removed field, a colour the UI cannot render,
or a schema-version bump in the Rust crate that the frame does not follow.
"""

import re
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

import harness

TYPES_TS = harness.ROOT / "web" / "src" / "types.ts"
SUMO_API_LIB_RS = harness.ROOT / "crates" / "sumo_api" / "src" / "lib.rs"

# The frame carries these three scalars per vehicle; the frontend's pose needs
# exactly three scalar inputs. Keep the mapping one-to-one.
FRAME_POSE_INPUTS = {"x", "y", "angleDeg"}
FRONTEND_POSE_FIELDS = {"x", "z", "rotationY"}


def union_members(source, type_name):
    match = re.search(rf"export type {type_name} =([^;]+);", source, re.S)
    if match is None:
        raise AssertionError(f"web/src/types.ts has no `export type {type_name}`")
    return {member.strip().strip("'\"") for member in match.group(1).split("|")}


def interface_fields(source, interface_name):
    match = re.search(rf"export interface {interface_name} \{{(.*?)\n\}}", source, re.S)
    if match is None:
        raise AssertionError(f"web/src/types.ts has no `interface {interface_name}`")
    return {
        line.split(":", 1)[0].strip()
        for line in match.group(1).splitlines()
        if ":" in line
    }


class FrontendFrameContractTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls._tmp = tempfile.TemporaryDirectory()
        work = Path(cls._tmp.name)
        net_path = harness.build_net(work)
        cls.net = harness.NetInfo(net_path)
        fcd = harness.run_simulation(work, seed=42, tag="frame")["fcd"]
        frames = [
            harness.frame_from_timestep(step, cls.net)
            for step in ET.parse(fcd).getroot().iter("timestep")
        ]
        cls.frame = max(frames, key=lambda frame: len(frame["vehicles"]))
        cls.frames = frames
        cls.types = TYPES_TS.read_text(encoding="utf8")

    @classmethod
    def tearDownClass(cls):
        cls._tmp.cleanup()

    def test_frame_version_matches_the_bridge_crate(self):
        match = re.search(r"SNAPSHOT_SCHEMA_VERSION: u32 = (\d+);", SUMO_API_LIB_RS.read_text("utf8"))
        self.assertIsNotNone(match, "crates/sumo_api/src/lib.rs has no SNAPSHOT_SCHEMA_VERSION")
        self.assertEqual(int(match.group(1)), self.frame["schemaVersion"])

    def test_frontend_pose_contract_is_filled_by_the_frame(self):
        self.assertEqual(interface_fields(self.types, "VehiclePose"), FRONTEND_POSE_FIELDS)
        self.assertEqual(len(FRAME_POSE_INPUTS), len(FRONTEND_POSE_FIELDS))
        for vehicle in self.frame["vehicles"]:
            for field in FRAME_POSE_INPUTS:
                self.assertIsInstance(vehicle[field], float, f"vehicle.{field}")

    def test_frontend_signal_colors_cover_the_frame_states(self):
        ui_colors = union_members(self.types, "SignalColor")
        self.assertEqual(ui_colors, {"green", "amber", "red"})
        frame_colors = {
            harness.signal_color(symbol)
            for frame in self.frames
            for light in frame["trafficLights"]
            for symbol in light["state"]
        }
        self.assertEqual(frame_colors, ui_colors,
                         "every frame colour must be renderable, and every UI colour reachable")

        fields = interface_fields(self.types, "SignalState")
        self.assertEqual(fields, {"ns", "ew", "label"})
        for frame in self.frames:
            for light in frame["trafficLights"]:
                colors = [harness.signal_color(symbol) for symbol in light["state"]]
                # One state symbol per controlled link: a two-axis UI can show both.
                self.assertGreaterEqual(len(colors), 2, light)
                self.assertTrue(all(color in ui_colors for color in colors))


if __name__ == "__main__":
    unittest.main()
