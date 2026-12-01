"""Deterministic SUMO run: same run identity -> same outputs, new seed -> new numbers."""

import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

import harness


def tripinfo_rows(path):
    """id -> (timeLoss, waitingTime, duration). Arrival order depends on the seed."""
    return {
        e.get("id"): (e.get("timeLoss"), e.get("waitingTime"), e.get("duration"))
        for e in ET.parse(path).getroot().iter("tripinfo")
    }


class DeterministicRunTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls._tmp = tempfile.TemporaryDirectory()
        cls.work = Path(cls._tmp.name)
        harness.build_net(cls.work)

    @classmethod
    def tearDownClass(cls):
        cls._tmp.cleanup()

    def test_same_seed_produces_identical_outputs(self):
        first = harness.run_simulation(self.work, seed=42, tag="first")
        second = harness.run_simulation(self.work, seed=42, tag="second")

        self.assertEqual(
            harness.without_comments(first["tripinfo"].read_text("utf8")),
            harness.without_comments(second["tripinfo"].read_text("utf8")),
            "tripinfo differs between two runs of the same run identity",
        )
        self.assertEqual(
            harness.without_comments(first["fcd"].read_text("utf8")),
            harness.without_comments(second["fcd"].read_text("utf8")),
            "fcd differs between two runs of the same run identity",
        )
        # <performance> holds wall-clock counters, not results; the rest must match.
        self.assertEqual(
            harness.strip_generated(first["statistic"].read_text("utf8")),
            harness.strip_generated(second["statistic"].read_text("utf8")),
            "statistic differs between two runs of the same run identity",
        )

    def test_seed_changes_a_metric(self):
        baseline = tripinfo_rows(
            harness.run_simulation(self.work, seed=42, tag="seed42")["tripinfo"]
        )
        other = tripinfo_rows(
            harness.run_simulation(self.work, seed=7, tag="seed7")["tripinfo"]
        )
        self.assertTrue(baseline, "the fixture must produce trips")
        self.assertEqual(set(baseline), set(other),
                         "a different seed must not change which vehicles drive")
        self.assertNotEqual(baseline, other, "seed 7 must change at least one metric")
        self.assertTrue(
            any(
                abs(float(a) - float(b)) > 1e-9
                for vehicle in baseline
                for a, b in zip(baseline[vehicle], other[vehicle])
            ),
            "the metric change must be larger than floating-point noise",
        )


if __name__ == "__main__":
    unittest.main()
