#!/usr/bin/env python3
"""Tests for the Massachusetts MUTCD rule catalog.

    python -m unittest discover -s data/standards/ma-mutcd/tests -v

Standard library only. The jsonschema cross-check runs when that package is
installed and is skipped otherwise, so the suite never needs a dependency.
"""

import json
import re
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

import validate  # noqa: E402

CATALOG = json.loads((ROOT / "catalog.json").read_text(encoding="utf-8"))
SCHEMA = json.loads((ROOT / "schema.json").read_text(encoding="utf-8"))
CASES = json.loads((ROOT / "tests" / "sample_cases.json").read_text(encoding="utf-8"))
RULES = {rule["id"]: rule for rule in CATALOG["rules"]}

# The extracted amendment text is research input, not part of the repo.
SOURCE_TEXT = Path("C:/Users/karti/AppData/Local/Temp/opencode/ma-mutcd-amendments-2026.txt")


def passing_inputs(rule):
    """Smallest input set that satisfies every check in the rule."""
    values = {}
    for check in rule["checks"]:
        op = check["op"]
        if op == "eq":
            values[check["input"]] = check["value"]
        elif op in ("min", "max"):
            values[check["input"]] = check["value"]
        elif op == "range":
            values[check["input"]] = check["min"]
        elif op == "in":
            values[check["input"]] = check["value"][0]
        elif op == "not_in":
            spec = next(i for i in rule["inputs"] if i["name"] == check["input"])
            banned = set(check["value"])
            candidates = [v for v in spec.get("values", []) if v not in banned]
            values[check["input"]] = candidates[0] if candidates else "__unlisted__"
    return values


def violating_value(rule, check):
    """A value that breaks this one check while leaving the input type valid."""
    op = check["op"]
    if op == "eq":
        value = check["value"]
        if isinstance(value, bool):
            return not value
        if isinstance(value, (int, float)):
            return value + 1
        return "__other__"
    if op == "min":
        return check["value"] - 1
    if op == "max":
        return check["value"] + 1
    if op == "range":
        return check["min"] - 1
    if op == "in":
        return "__other__"
    if op == "not_in":
        return check["value"][0]
    raise AssertionError(f"unhandled op {op}")


class CatalogShapeTest(unittest.TestCase):
    def test_catalog_is_valid(self):
        errors = validate.validate_catalog(CATALOG)
        self.assertEqual(errors, [], "\n".join(errors))

    def test_catalog_matches_json_schema(self):
        try:
            import jsonschema
        except ImportError:
            self.skipTest("jsonschema not installed")
        jsonschema.Draft202012Validator(SCHEMA).validate(CATALOG)

    def test_validator_rejects_broken_rules(self):
        import copy

        broken = copy.deepcopy(CATALOG)
        first = broken["rules"][0]
        first["severity"] = "warning" if first["severity"] != "warning" else "error"
        broken["rules"].append(copy.deepcopy(first))
        broken["rules"][1]["checks"][0]["input"] = "no_such_input"
        errors = "\n".join(validate.validate_catalog(broken))
        self.assertIn("must be", errors)          # severity disagrees with kind
        self.assertIn("duplicate rule id", errors)
        self.assertIn("undeclared input", errors)

    def test_covers_all_five_categories(self):
        self.assertEqual(
            {rule["category"] for rule in CATALOG["rules"]},
            {"markings", "bus", "signals", "pedestrian", "bicycle"},
        )

    def test_every_rule_cites_a_page_and_url(self):
        for rule in CATALOG["rules"]:
            self.assertTrue(rule["source_url"].startswith("https://"), rule["id"])
            self.assertRegex(rule["page"], r"^[0-9]+[A-Z]?-[0-9]+$", rule["id"])


class RuleEvaluationTest(unittest.TestCase):
    def test_every_rule_passes_on_satisfying_inputs(self):
        for rule in CATALOG["rules"]:
            with self.subTest(rule=rule["id"]):
                passed, failures = validate.evaluate_rule(rule, passing_inputs(rule))
                self.assertTrue(passed, failures)

    def test_every_check_can_fail(self):
        for rule in CATALOG["rules"]:
            base = passing_inputs(rule)
            for check in rule["checks"]:
                with self.subTest(rule=rule["id"], check=check["input"]):
                    inputs = dict(base)
                    inputs[check["input"]] = violating_value(rule, check)
                    passed, failures = validate.evaluate_rule(rule, inputs)
                    self.assertFalse(passed, "rule accepted a violating value")
                    self.assertIn(check["input"], [name for name, _ in failures])

    def test_missing_input_is_reported_not_ignored(self):
        rule = RULES["MA-MUTCD-3A.04-02A"]
        passed, failures = validate.evaluate_rule(rule, {})
        self.assertFalse(passed)
        self.assertIn("missing required input", failures[0][1])

    def test_boolean_is_not_a_number(self):
        rule = RULES["MA-MUTCD-3A.04-02A"]
        passed, _ = validate.evaluate_rule(rule, {"normal_line_width_in": True})
        self.assertFalse(passed)

    def test_severity_follows_kind(self):
        for rule in CATALOG["rules"]:
            self.assertEqual(
                rule["severity"], validate.SEVERITY_OF_KIND[rule["kind"]], rule["id"]
            )


class SampleCaseTest(unittest.TestCase):
    def test_sample_cases(self):
        for case in CASES["cases"]:
            with self.subTest(case=case["id"]):
                rule = RULES[case["rule"]]
                passed, failures = validate.evaluate_rule(rule, case["inputs"])
                self.assertEqual(
                    passed,
                    case["expect"] == "pass",
                    f"{case['id']}: {failures}",
                )

    def test_case_rule_ids_exist(self):
        for case in CASES["cases"]:
            self.assertIn(case["rule"], RULES, case["id"])


class ParaphraseTest(unittest.TestCase):
    def test_no_long_verbatim_run_from_source(self):
        if not SOURCE_TEXT.exists():
            self.skipTest("extracted amendment text not present")
        source = re.sub(r"\s+", " ", SOURCE_TEXT.read_text(encoding="utf-8")).lower()
        window = 10
        for rule in CATALOG["rules"]:
            words = re.sub(r"[^a-z0-9 ]", " ", rule["paraphrase"].lower()).split()
            for start in range(len(words) - window + 1):
                run = " ".join(words[start:start + window])
                self.assertNotIn(run, source, f"{rule['id']} copies: {run}")


if __name__ == "__main__":
    unittest.main()
