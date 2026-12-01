"""OSM fixture -> netconvert: the product path must build the intersection network."""

import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

import harness


class OsmNetconvertFixtureTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls._tmp = tempfile.TemporaryDirectory()
        cls.work = Path(cls._tmp.name)
        cls.net = harness.build_net(cls.work)
        cls.root = ET.parse(cls.net).getroot()

    @classmethod
    def tearDownClass(cls):
        cls._tmp.cleanup()

    def test_center_junction_is_signalized(self):
        junctions = {j.get("id"): j for j in self.root.iter("junction") if j.get("type")}
        self.assertIn("1", junctions)
        self.assertEqual(junctions["1"].get("type"), "traffic_light")

        programs = {
            logic.get("id"): [
                (float(p.get("duration")), p.get("state")) for p in logic.iter("phase")
            ]
            for logic in self.root.iter("tlLogic")
        }
        self.assertEqual(list(programs), ["1"])
        phases = programs["1"]
        # Two vehicle phases with a yellow and an all-red after each (6 phases for
        # this 4-way junction); the count is netconvert's, the invariants are ours.
        self.assertGreaterEqual(len(phases), 4, phases)
        self.assertEqual(sum(1 for _, state in phases if "G" in state or "g" in state), 2, phases)
        self.assertTrue(all(duration > 0 for duration, _ in phases), phases)
        self.assertEqual(len({len(state) for _, state in phases}), 1, "one char per link")

    def test_every_approach_has_two_lanes_per_direction(self):
        edges = [
            e for e in self.root.iter("edge")
            if e.get("function") != "internal"
        ]
        # Four OSM ways, each split into a forward and a backward edge.
        self.assertEqual(len(edges), 8)
        self.assertEqual({e.get("id") for e in edges},
                         {"10", "-10", "20", "-20", "30", "-30", "40", "-40"})
        for edge in edges:
            lanes = list(edge.iter("lane"))
            self.assertEqual(len(lanes), 2, edge.get("id"))
            for lane in lanes:
                self.assertGreater(float(lane.get("length")), 0.0, lane.get("id"))
                self.assertGreater(float(lane.get("speed")), 0.0, lane.get("id"))
                # netconvert omits width/allow when the default applies.
                if lane.get("width") is not None:
                    self.assertGreater(float(lane.get("width")), 0.0, lane.get("id"))

    def test_netconvert_is_deterministic(self):
        with tempfile.TemporaryDirectory() as other:
            harness.build_net(Path(other))
            first = harness.without_comments(self.net.read_text(encoding="utf8"))
            second = harness.without_comments((Path(other) / "net.xml").read_text("utf8"))
        self.assertEqual(first, second, "same OSM input must build the same network")


if __name__ == "__main__":
    unittest.main()
