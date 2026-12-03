"""Per-lane turn movements (`road.lane_movements`): explicit connections, validation, and
backward compatibility. Lane index 0 is the rightmost lane (SUMO convention).
"""
import copy
import json
import os
import shutil
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

import scenario  # noqa: E402

SAMPLE = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                      "samples", "ma-intersection.json")


def sample():
    with open(SAMPLE, "r", encoding="utf-8") as handle:
        return json.load(handle)


def with_movements(movements):
    document = sample()
    document["road"]["lane_movements"] = movements
    return document


def connections(document):
    text = scenario.connections_xml(document)
    root = ET.fromstring(text)
    return [(c.get("from"), c.get("to"), int(c.get("fromLane")), int(c.get("toLane")))
            for c in root.iter("connection")]


class LaneMovementTests(unittest.TestCase):
    def test_without_lane_movements_nothing_changes(self):
        document = sample()
        self.assertIsNone(scenario.connections_xml(document))
        self.assertEqual(scenario.validate_scenario(document), [])
        self.assertNotIn("lane_movements", scenario.canonical_json(document))

    def test_left_only_rightmost_lane_forbids_through(self):
        # west_in heads east; its rightmost lane (0) is left-only, lane 1 is through-right.
        found = connections(with_movements({"west_in": ["left", "through_right"]}))
        lane0 = [c for c in found if c[2] == 0]
        # Left of an eastbound approach is north.
        self.assertEqual(lane0, [("west_in", "north_out", 0, 1)])
        self.assertFalse(any(c[1] == "east_out" for c in lane0))
        lane1 = sorted(c for c in found if c[2] == 1)
        self.assertEqual(lane1, [("west_in", "east_out", 1, 1), ("west_in", "south_out", 1, 0)])

    def test_right_goes_to_the_rightmost_target_lane(self):
        found = connections(with_movements({"south_in": ["right", "through"]}))
        # Northbound: right is east.
        self.assertIn(("south_in", "east_out", 0, 0), found)
        self.assertIn(("south_in", "north_out", 1, 1), found)
        self.assertEqual(len(found), 2)

    def test_all_covers_every_turn_but_not_the_u_turn(self):
        found = connections(with_movements({"west_in": ["all", "all"]}))
        self.assertEqual({c[1] for c in found}, {"north_out", "east_out", "south_out"})
        self.assertNotIn("west_out", {c[1] for c in found})

    def test_unknown_movement_is_rejected(self):
        document = with_movements({"west_in": ["left", "uturn"]})
        issues = scenario.validate_scenario(document)
        self.assertEqual([i["path"] for i in issues], ["road.lane_movements.west_in[1]"])
        with self.assertRaises(scenario.CompileError):
            scenario.connections_xml(document)

    def test_wrong_lane_count_and_unknown_edge_are_rejected(self):
        paths = [i["path"] for i in scenario.validate_scenario(with_movements({"west_in": ["left"]}))]
        self.assertEqual(paths, ["road.lane_movements.west_in"])
        paths = [i["path"] for i in scenario.validate_scenario(with_movements({"nowhere": ["left"]}))]
        self.assertEqual(paths, ["road.lane_movements.nowhere"])

    def test_movement_without_a_target_edge_is_an_error(self):
        document = with_movements({"west_in": ["left", "through"]})
        # Drop the north leg's outgoing edge: nothing is left for the left-only lane.
        document["road"]["edges"] = [e for e in document["road"]["edges"]
                                     if e["id"] != "north_out"]
        with self.assertRaises(scenario.CompileError) as raised:
            scenario.connections_xml(document)
        self.assertIn("lane 0 of edge 'west_in'", str(raised.exception))

    def test_a_missing_turn_is_skipped_when_the_lane_has_another(self):
        document = with_movements({"west_in": ["left_through", "through"]})
        document["road"]["edges"] = [e for e in document["road"]["edges"]
                                     if e["id"] != "north_out"]
        found = connections(document)
        self.assertEqual([c for c in found if c[2] == 0], [("west_in", "east_out", 0, 0)])

    @unittest.skipUnless(shutil.which("netconvert"), "netconvert not installed")
    def test_netconvert_honours_the_connections(self):
        out = tempfile.mkdtemp()
        try:
            document = with_movements({"west_in": ["left", "through_right"]})
            net = scenario.compile_network(document, shutil.which("netconvert"), out)
            root = ET.parse(net).getroot()
            lane0 = [c for c in root.iter("connection")
                     if c.get("from") == "west_in" and c.get("fromLane") == "0"]
            self.assertEqual({c.get("to") for c in lane0}, {"north_out"})
        finally:
            shutil.rmtree(out, ignore_errors=True)


if __name__ == "__main__":
    unittest.main()
