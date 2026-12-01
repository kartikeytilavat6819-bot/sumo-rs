import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
import scenario_compiler as sc

FIXTURE = ROOT / "tests" / "fixtures" / "four_leg_intersection.json"


class TestScenarioCompiler(unittest.TestCase):
    def setUp(self):
        self.scenario = json.loads(FIXTURE.read_text(encoding="utf-8"))

    def test_load_fixture(self):
        self.assertEqual(self.scenario["schema_version"], 1)
        self.assertEqual(self.scenario["id"], "four_leg_intersection")

    def test_generate_nod_xml(self):
        with tempfile.TemporaryDirectory() as d:
            p = sc.generate_nod_xml(self.scenario, Path(d) / "t.nod.xml")
            text = p.read_text()
            self.assertIn("<nodes>", text)
            self.assertIn('id="center"', text)
            self.assertIn('type="traffic_light"', text)

    def test_generate_edg_xml_contains_cross_section(self):
        with tempfile.TemporaryDirectory() as d:
            p = sc.generate_edg_xml(self.scenario, Path(d) / "t.edg.xml")
            text = p.read_text()
            self.assertIn("<edges>", text)
            self.assertIn('allow="bus"', text)
            self.assertIn('allow="bicycle"', text)
            self.assertIn('allow="emergency"', text)
            self.assertIn('allow="pedestrian"', text)
            self.assertIn('disallow="all"', text)

    def test_generate_rou_xml(self):
        with tempfile.TemporaryDirectory() as d:
            p = sc.generate_rou_xml(self.scenario, Path(d) / "t.rou.xml")
            text = p.read_text()
            self.assertIn("<routes>", text)
            self.assertIn('type="bus"', text)
            self.assertIn('type="bike"', text)
            self.assertIn("f_north_south_0", text)

    def test_generate_add_xml(self):
        with tempfile.TemporaryDirectory() as d:
            p = sc.generate_add_xml(self.scenario, Path(d) / "t.add.xml")
            text = p.read_text()
            self.assertIn("<additional>", text)
            self.assertIn("<busStop", text)
            self.assertIn("<tlLogic", text)
            self.assertIn("det_", text)

    def test_compile_runs_netconvert(self):
        with tempfile.TemporaryDirectory() as d:
            res = sc.compile_scenario(self.scenario, d, stem="four_leg", run=True)
            self.assertEqual(res["netconvert_returncode"], 0, res.get("netconvert_stderr"))
            self.assertTrue(Path(res["net"]).exists())

    def test_deterministic_seed(self):
        with tempfile.TemporaryDirectory() as d1, tempfile.TemporaryDirectory() as d2:
            r1 = sc.compile_scenario(self.scenario, d1, stem="four_leg", seed=42, run=True)
            r2 = sc.compile_scenario(self.scenario, d2, stem="four_leg", seed=42, run=True)
            self.assertEqual(r1["netconvert_returncode"], 0)
            self.assertEqual(r2["netconvert_returncode"], 0)
            import re
            for key in ("nod", "edg", "rou", "add"):
                self.assertEqual(Path(r1[key]).read_bytes(), Path(r2[key]).read_bytes())
            self.assertEqual(r1["netconvert_returncode"], r2["netconvert_returncode"])

    def test_scenario_compiler_class(self):
        c = sc.ScenarioCompiler(seed=7)
        with tempfile.TemporaryDirectory() as d:
            res = c.compile(self.scenario, d, stem="x", run=False)
            self.assertIn("nod", res)


if __name__ == "__main__":
    unittest.main()
