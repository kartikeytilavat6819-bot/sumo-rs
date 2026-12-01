"""FCD -> Snapshot v1: the step stream the browser receives.

The bridge contract (crates/sumo_api/README.md) says one complete snapshot per
step: camelCase keys, SI units, `roadId`/`laneId` from TraCI. These tests derive
that snapshot from real SUMO FCD output and check every field the UI relies on.
"""

import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

import harness

FCD_VEHICLE_FIELDS = ("id", "x", "y", "angle", "type", "speed", "lane", "pos")


class FcdSnapshotContractTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls._tmp = tempfile.TemporaryDirectory()
        cls.work = Path(cls._tmp.name)
        net_path = harness.build_net(cls.work)
        cls.net = harness.NetInfo(net_path)
        cls.fcd = harness.run_simulation(cls.work, seed=42, tag="fcd")["fcd"]
        cls.timesteps = list(ET.parse(cls.fcd).getroot().iter("timestep"))
        cls.frames = [harness.frame_from_timestep(ts, cls.net) for ts in cls.timesteps]

    @classmethod
    def tearDownClass(cls):
        cls._tmp.cleanup()

    def test_every_timestep_is_a_complete_valid_snapshot(self):
        self.assertTrue(self.frames, "FCD has no timesteps")
        for frame in self.frames:
            harness.validate_snapshot(frame, self.net)
        busiest = max(len(frame["vehicles"]) for frame in self.frames)
        self.assertGreaterEqual(busiest, 4, "the fixture must have traffic on every approach")

    def test_fcd_declares_the_fields_the_bridge_needs(self):
        checked = 0
        for timestep in self.timesteps:
            for vehicle in timestep.iter("vehicle"):
                checked += 1
                for field in FCD_VEHICLE_FIELDS:
                    self.assertIsNotNone(vehicle.get(field), f"FCD vehicle missing {field}")
        self.assertGreater(checked, 0, "FCD has no vehicles to map")

    def test_signal_state_cycles_through_every_phase(self):
        program = self.net.signal_programs["1"]
        seen = {light["phaseIndex"] for frame in self.frames for light in frame["trafficLights"]}
        self.assertEqual(seen, set(range(len(program))),
                         "the static program must run every phase within the run")
        for frame in self.frames:
            for light in frame["trafficLights"]:
                colors = {harness.signal_color(symbol) for symbol in light["state"]}
                self.assertTrue(colors <= {"green", "amber", "red"}, colors)

    def test_an_empty_step_is_a_valid_snapshot(self):
        # Playback keeps stepping after the last arrival; the UI gets an empty frame.
        empty = [frame for frame in self.frames if not frame["vehicles"]]
        self.assertTrue(empty, "the run must end with an empty step")
        for frame in empty:
            harness.validate_snapshot(frame, self.net)
        self.assertEqual(self.frames[-1]["vehicles"], [])

    def test_vehicle_types_come_from_the_route_file(self):
        types = {
            vehicle["typeId"]
            for frame in self.frames
            for vehicle in frame["vehicles"]
        }
        self.assertEqual(types, {"car"})


if __name__ == "__main__":
    unittest.main()
