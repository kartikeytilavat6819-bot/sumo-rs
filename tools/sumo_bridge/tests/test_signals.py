"""Signal-plan validation (MVP spec section 5, gap G3) in the bridge's mirror of
`crates/scenario` validation: duplicate greens, conflicts inside a phase, uncovered
movements and phase sanity. Each case mirrors a test in `crates/scenario/tests/signals.rs`.
"""
import copy
import json
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

import scenario  # noqa: E402

SAMPLE = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                      "samples", "ma-intersection.json")


def sample():
    with open(SAMPLE, "r", encoding="utf-8") as handle:
        return json.load(handle)


def issues(document):
    return scenario.validate_scenario(document)


def paths(document):
    return [issue["path"] for issue in issues(document)]


def movement(from_edge, to_edge, turn="straight", indication="green"):
    return {"from_edge": from_edge, "to_edge": to_edge, "turn": turn, "indication": indication}


def phase(name, duration_s, movements=None):
    return {"name": name, "duration_s": duration_s, "movements": movements or []}


def two_green_plan():
    """Two protected through greens on each axis, separated by all-red clearance."""
    return [
        phase("north-south green", 24.0, [
            movement("south_in", "north_out"),
            movement("north_in", "south_out"),
        ]),
        phase("all red", 3.0),
        phase("east-west green", 24.0, [
            movement("west_in", "east_out"),
            movement("east_in", "west_out"),
        ]),
        phase("all red clearance", 3.0),
    ]


def document_with(phases):
    document = sample()
    document["signals"]["plans"][0]["phases"] = phases
    document["signals"]["plans"][0]["offset_s"] = 0.0
    return document


class SignalValidationTest(unittest.TestCase):
    def test_a_bundled_four_approach_plan_with_two_greens_stays_valid(self):
        self.assertEqual(issues(sample()), [])

    def test_a_four_approach_plan_with_two_greens_and_clearance_is_valid(self):
        self.assertEqual(issues(document_with(two_green_plan())), [])

    def test_a_movement_cannot_be_green_in_two_phases(self):
        phases = two_green_plan()
        phases[2]["movements"].append(movement("south_in", "north_out"))
        found = issues(document_with(phases))
        self.assertEqual(len(found), 1)
        self.assertEqual(found[0]["path"], "signals.plans[0].phases[2].movements[2]")
        self.assertEqual(found[0]["message"], "is already green in phases[0] of this plan")

    def test_a_repeat_inside_one_phase_does_not_trigger_the_plan_rule(self):
        # The bridge does not mirror the Rust in-phase duplicate check, but the plan-level
        # rule must still stay quiet about a repeat inside a single phase.
        phases = two_green_plan()
        phases[0]["movements"].append(movement("south_in", "north_out"))
        messages = [issue["message"] for issue in issues(document_with(phases))]
        self.assertEqual(messages, [])

    def test_movements_leaving_the_same_approach_cannot_both_be_green(self):
        phases = two_green_plan()
        phases[0]["movements"].append(movement("south_in", "west_out", "left"))
        found = issues(document_with(phases))
        self.assertEqual(len(found), 1)
        self.assertEqual(found[0]["path"], "signals.plans[0].phases[0].movements[2]")
        self.assertEqual(found[0]["message"],
                         "conflicts with another green movement leaving the same approach")

    def test_movements_entering_the_same_exit_cannot_both_be_green(self):
        phases = two_green_plan()
        phases[2]["movements"].append(movement("south_in", "east_out", "left"))
        found = [issue for issue in issues(document_with(phases))
                 if "entering the same exit" in issue["message"]]
        self.assertEqual([issue["path"] for issue in found],
                         ["signals.plans[0].phases[2].movements[2]"])

    def test_opposing_left_turns_cannot_both_be_green(self):
        phases = two_green_plan()
        phases.append(phase("protected lefts", 10.0, [
            movement("south_in", "west_out", "left"),
            movement("north_in", "east_out", "left"),
        ]))
        found = issues(document_with(phases))
        self.assertEqual(len(found), 1)
        self.assertEqual(found[0]["path"], "signals.plans[0].phases[4].movements[1]")
        self.assertEqual(found[0]["message"],
                         "conflicts with an opposing left turn that is also green")

    def test_non_opposing_left_turns_do_not_conflict(self):
        phases = two_green_plan()
        phases.append(phase("protected lefts", 10.0, [
            movement("west_in", "south_out", "left"),
            movement("south_in", "east_out", "left"),
        ]))
        self.assertEqual(issues(document_with(phases)), [])

    def test_a_through_movement_without_a_green_phase_is_uncovered(self):
        phases = two_green_plan()
        for item in phases[2]["movements"]:
            item["indication"] = "yellow"
        found = issues(document_with(phases))
        self.assertEqual(len(found), 1)
        self.assertEqual(found[0]["path"], "signals.plans[0].phases")
        self.assertEqual(found[0]["message"],
                         "no phase gives a green indication to the through movement "
                         "'east_in' -> 'west_out', 'west_in' -> 'east_out'")

    def test_a_plan_without_movements_is_accepted_like_the_osm_import(self):
        """osm.py writes empty green/clearance phases and lets netconvert build the program."""
        document = sample()
        document["signals"]["plans"][0]["phases"] = [
            phase("green 1", 24.0), phase("clearance 1", 3.0),
            phase("green 2", 24.0), phase("clearance 2", 3.0),
        ]
        self.assertEqual(issues(document), [])

    def test_a_green_named_phase_must_list_its_movements(self):
        phases = two_green_plan()
        phases.append(phase("late green", 5.0))
        found = issues(document_with(phases))
        self.assertEqual(len(found), 1)
        self.assertEqual(found[0]["path"], "signals.plans[0].phases[4].movements")
        self.assertEqual(found[0]["message"], "a green phase must list the movements it controls")

    def test_a_phase_duration_must_be_greater_than_zero(self):
        phases = two_green_plan()
        phases[1]["duration_s"] = 0
        found = issues(document_with(phases))
        self.assertEqual(len(found), 1)
        self.assertEqual(found[0]["path"], "signals.plans[0].phases[1].duration_s")
        self.assertEqual(found[0]["message"], "must be greater than zero")

    def test_a_cycle_longer_than_240_seconds_is_rejected(self):
        phases = two_green_plan()
        phases[2]["duration_s"] = 211.0
        found = issues(document_with(phases))
        self.assertEqual(len(found), 1)
        self.assertEqual(found[0]["path"], "signals.plans[0].phases")
        self.assertEqual(found[0]["message"], "cycle length must not exceed 240 s")

    def test_an_unknown_node_leaves_the_plan_unchecked_but_reported(self):
        document = document_with(two_green_plan())
        document["signals"]["plans"][0]["node_id"] = "nowhere"
        self.assertEqual(paths(document), ["signals.plans[0].node_id"])

    def test_a_document_without_geometry_uses_the_node_positions(self):
        document = document_with(two_green_plan())
        for edge in document["road"]["edges"]:
            edge.pop("geometry", None)
        self.assertEqual(issues(document), [])

    def test_a_copy_of_the_sample_is_unchanged_by_validation(self):
        document = sample()
        before = copy.deepcopy(document)
        issues(document)
        self.assertEqual(document, before)


if __name__ == "__main__":
    unittest.main()
