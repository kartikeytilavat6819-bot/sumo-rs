"""Validate the Massachusetts bicycle-facility catalog and execute its embedded cases."""

import json
from pathlib import Path
import unittest


CATALOG_PATH = Path(__file__).resolve().parents[1] / "catalog.json"
MISSING = object()
OUTCOMES = {
    "pass",
    "error",
    "warning",
    "exception",
    "information",
    "not_evaluated",
    "not_applicable",
}


def lookup(values, path):
    if path in values:
        return values[path]
    current = values
    for part in path.split("."):
        if not isinstance(current, dict) or part not in current:
            return MISSING
        current = current[part]
    return current


def evaluate_condition(condition, values):
    """Return True, False, or None when the condition cannot be evaluated."""
    operator = condition["operator"]

    if operator == "manual":
        return None
    if operator == "constant":
        return condition["value"] is True
    if operator in {"all", "any"}:
        results = [evaluate_condition(item, values) for item in condition["conditions"]]
        if operator == "all":
            if False in results:
                return False
            return None if None in results else True
        if True in results:
            return True
        return None if None in results else False

    actual = lookup(values, condition["field"])
    if operator == "lte_field":
        other = lookup(values, condition["other_field"])
        if actual is MISSING or other is MISSING:
            return None
        try:
            return actual <= other
        except TypeError:
            return None

    if actual is MISSING:
        return None

    try:
        if operator == "eq":
            return actual == condition["value"]
        if operator == "neq":
            return actual != condition["value"]
        if operator == "gt":
            return actual > condition["value"]
        if operator == "gte":
            return actual >= condition["value"]
        if operator == "lt":
            return actual < condition["value"]
        if operator == "lte":
            return actual <= condition["value"]
        if operator == "between":
            lower, upper = condition["value"]
            return lower <= actual <= upper
        if operator == "in":
            return actual in condition["value"]
        if operator == "not_in":
            return actual not in condition["value"]
    except TypeError:
        return None

    raise ValueError(f"Unsupported condition operator: {operator}")


def evidence_present(values, field):
    value = lookup(values, field)
    return value is not MISSING and value not in (None, "", False, [], {})


def evaluate_rule(rule, context, inputs):
    values = dict(context)
    values.update(inputs)

    applicable = evaluate_condition(rule["applicability"], values)
    if applicable is False:
        return "not_applicable"
    if applicable is None:
        return "not_evaluated"

    satisfied = evaluate_condition(rule["check"], values)
    if satisfied is None:
        return "not_evaluated"
    if satisfied:
        return "information" if rule["severity"] == "information" else "pass"

    exception = rule.get("exception")
    if exception is not None:
        exception_applies = evaluate_condition(exception["when"], values) is True
        documented = all(evidence_present(values, field) for field in exception["required_evidence"])
        if exception_applies and documented:
            return "exception"

    return rule["severity"]


class CatalogTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.catalog = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))
        cls.rules = cls.catalog["rules"]
        cls.by_id = {rule["id"]: rule for rule in cls.rules}
        cls.sources = {source["id"]: source for source in cls.catalog["sources"]}

    def test_catalog_identity_and_coverage(self):
        self.assertEqual(self.catalog["schema_version"], "1.0")
        self.assertEqual(self.catalog["catalog_id"], "ma-separated-bike-facilities")
        self.assertEqual(self.catalog["jurisdiction"], "US-MA")
        self.assertEqual(self.catalog["coverage"]["status"], "partial")
        self.assertTrue(self.catalog["coverage"]["not_evaluated"])
        self.assertEqual(
            set(self.catalog["coverage"]["categories"]),
            {"width", "buffer", "intersection", "mixing_zone", "signal", "turn_on_red", "bus_stop"},
        )

    def test_source_provenance(self):
        guide = self.sources["massdot-separated-bike-guide-2015"]
        self.assertEqual(guide["publisher"], "Massachusetts Department of Transportation")
        self.assertEqual(guide["edition"], "2015")
        self.assertTrue(guide["url"].startswith("https://www.mass.gov/"))
        self.assertRegex(guide["sha256"], r"^[0-9a-f]{64}$")
        self.assertEqual(set(guide["chapter_sha256"]), {"3", "4", "5", "6"})
        for digest in guide["chapter_sha256"].values():
            self.assertRegex(digest, r"^[0-9a-f]{64}$")

        mutcd = self.sources["ma-mutcd-amendments-2026"]
        self.assertEqual(mutcd["edition"], "January 2026")
        self.assertEqual(mutcd["effective_on"], "2026-01")
        self.assertRegex(mutcd["sha256"], r"^[0-9a-f]{64}$")

    def test_required_rule_metadata(self):
        required = {
            "id", "category", "title", "rule_kind", "source", "edition", "section",
            "applicability", "severity", "requirement", "check", "tests",
        }
        seen = set()
        for rule in self.rules:
            with self.subTest(rule=rule["id"]):
                self.assertTrue(required <= rule.keys(), required - rule.keys())
                self.assertNotIn(rule["id"], seen)
                seen.add(rule["id"])
                self.assertIn(rule["source"], self.sources)
                self.assertEqual(rule["edition"], self.sources[rule["source"]]["edition"])
                self.assertIn(rule["category"], self.catalog["coverage"]["categories"])
                self.assertIn(rule["severity"], {"error", "warning", "information"})
                self.assertTrue(rule["section"])
                self.assertTrue(rule["requirement"])
                self.assertTrue(rule["tests"])
                names = [test["name"] for test in rule["tests"]]
                self.assertEqual(len(names), len(set(names)))
                for test in rule["tests"]:
                    self.assertIn(test["expected"], OUTCOMES)
                    self.assertIsInstance(test["context"], dict)
                    self.assertIsInstance(test["input"], dict)

    def test_embedded_rule_cases(self):
        defaults = self.catalog["test_defaults"]["context"]
        for rule in self.rules:
            for test in rule["tests"]:
                with self.subTest(rule=rule["id"], case=test["name"]):
                    context = dict(defaults)
                    context.update(test["context"])
                    actual = evaluate_rule(rule, context, test["input"])
                    self.assertEqual(actual, test["expected"])

    def test_every_category_has_rules(self):
        counts = {}
        for rule in self.rules:
            counts[rule["category"]] = counts.get(rule["category"], 0) + 1
        for category in self.catalog["coverage"]["categories"]:
            with self.subTest(category=category):
                self.assertGreaterEqual(counts.get(category, 0), 6)

    def test_width_table_transcription(self):
        expected = {
            "MA-BIKE-WIDTH-001": 6.5, "MA-BIKE-WIDTH-002": 5.0,
            "MA-BIKE-WIDTH-003": 8.0, "MA-BIKE-WIDTH-004": 6.5,
            "MA-BIKE-WIDTH-005": 10.0, "MA-BIKE-WIDTH-006": 8.0,
            "MA-BIKE-WIDTH-007": 10.0, "MA-BIKE-WIDTH-008": 8.0,
            "MA-BIKE-WIDTH-009": 11.0, "MA-BIKE-WIDTH-010": 10.0,
            "MA-BIKE-WIDTH-011": 14.0, "MA-BIKE-WIDTH-012": 11.0,
        }
        for rule_id, value in expected.items():
            with self.subTest(rule=rule_id):
                self.assertEqual(self.by_id[rule_id]["source_value_ft"], value)

    def test_sub_five_foot_requires_documented_exception(self):
        rule = self.by_id["MA-BIKE-WIDTH-013"]
        self.assertEqual(rule["severity"], "error")
        context = dict(self.catalog["test_defaults"]["context"])
        self.assertEqual(evaluate_rule(rule, context, {"facility.bike_lane_width_ft": 4.9}), "error")
        self.assertEqual(
            evaluate_rule(rule, context, {
                "facility.bike_lane_width_ft": 4.9,
                "approvals.design_exception": True,
                "approvals.design_exception_reference": "exception letter",
            }),
            "exception",
        )

    def test_bus_stop_cross_references(self):
        # A 4 ft lane at a stop is only permitted together with the sub-5 ft exception rule.
        stop_rule = self.by_id["MA-BIKE-BUS-003"]
        exception_rule = self.by_id["MA-BIKE-WIDTH-013"]
        defaults = self.catalog["test_defaults"]["context"]
        context = dict(defaults)
        context.update({"bus.stop_present": True, "bus.lane_narrowed_at_stop": True})
        self.assertEqual(evaluate_rule(stop_rule, context, {"facility.bike_lane_width_ft": 4}), "pass")
        self.assertEqual(evaluate_rule(exception_rule, context, {"facility.bike_lane_width_ft": 4}),
                         "error")

    def test_mixing_zone_only_one_way(self):
        rule = self.by_id["MA-BIKE-MIX-001"]
        context = dict(self.catalog["test_defaults"]["context"])
        context.update({"intersection.type": "mixing_zone", "facility.operation": "two-way"})
        self.assertEqual(evaluate_rule(rule, context, {"signage.r10_11_present": False}), "error")

    def test_mutcd_turn_on_red_requires_sign(self):
        rule = self.by_id["MA-BIKE-NTOR-009"]
        context = dict(self.catalog["test_defaults"]["context"])
        context.update({
            "signal.red_arrow_displayed": True,
            "turn_on_red.prohibited_across_movement": True,
        })
        self.assertEqual(evaluate_rule(rule, context, {"signage.r10_11_present": False}), "error")
        self.assertEqual(evaluate_rule(rule, context, {"signage.r10_11_present": True}), "pass")

    def test_information_rules_are_not_failures(self):
        rule = self.by_id["MA-BIKE-BUFFER-010"]
        self.assertEqual(rule["severity"], "information")
        context = dict(self.catalog["test_defaults"]["context"])
        context.update({"crossing.control": "uncontrolled", "crossing.type": "bike"})
        self.assertEqual(evaluate_rule(rule, context, {}), "information")

    def test_condition_unknown_semantics(self):
        values = {"known": True}
        self.assertIsNone(evaluate_condition({"operator": "eq", "field": "missing", "value": True}, values))
        self.assertFalse(
            evaluate_condition(
                {"operator": "all", "conditions": [
                    {"operator": "eq", "field": "known", "value": True},
                    {"operator": "eq", "field": "missing", "value": True},
                ]}, values))
        self.assertTrue(
            evaluate_condition(
                {"operator": "any", "conditions": [
                    {"operator": "eq", "field": "known", "value": True},
                    {"operator": "eq", "field": "missing", "value": True},
                ]}, values))


if __name__ == "__main__":
    unittest.main()
