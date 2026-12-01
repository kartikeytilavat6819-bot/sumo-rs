"""Validate the MBTA catalog and execute its embedded rule cases."""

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
        if operator == "gte_field":
            other = lookup(values, condition["other_field"])
            if actual is MISSING or other is MISSING:
                return None
            try:
                return actual >= other
            except TypeError:
                return None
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
        cls.sources = {source["id"]: source for source in cls.catalog["sources"]}

    def test_catalog_identity_and_coverage(self):
        self.assertEqual(self.catalog["schema_version"], "1.0")
        self.assertEqual(self.catalog["catalog_id"], "mbta-bus-stop-operations")
        self.assertEqual(self.catalog["jurisdiction"], "US-MA")
        self.assertEqual(self.catalog["coverage"]["status"], "partial")
        self.assertTrue(self.catalog["coverage"]["not_evaluated"])
        self.assertEqual(
            set(self.catalog["coverage"]["categories"]),
            {"placement", "length", "accessibility", "dwell", "bike_conflict", "queue_jump"},
        )

    def test_source_provenance(self):
        source = self.sources["mbta-bus-stop-design-guide-2025"]
        self.assertEqual(source["edition"], "February 2025")
        self.assertEqual(source["publisher"], "Massachusetts Bay Transportation Authority")
        self.assertTrue(source["url"].startswith("https://cdn.mbta.com/"))
        self.assertRegex(source["sha256"], r"^[0-9a-f]{64}$")
        self.assertEqual(source["authorization"], "Public MBTA design guide; criteria paraphrased, no guide text reproduced")

    def test_required_rule_metadata(self):
        required = {
            "id",
            "category",
            "title",
            "rule_kind",
            "source",
            "edition",
            "section",
            "applicability",
            "severity",
            "requirement",
            "check",
            "tests",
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
                self.assertTrue(rule["section"].startswith("Chapter "))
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

    def test_table_4_1_transcription(self):
        expected = {
            "MBTA-BS-LEN-001": {"40": 65, "60": 85},
            "MBTA-BS-LEN-002": {"40": 88, "60": 108},
            "MBTA-BS-LEN-003": {"40": 100, "60": 120},
            "MBTA-BS-LEN-004": {"40": 98, "60": 118},
            "MBTA-BS-LEN-005": {"40": 95, "60": 115},
            "MBTA-BS-LEN-006": {"40": 45, "60": 65},
            "MBTA-BS-LEN-007": {"40": 48, "60": 68},
            "MBTA-BS-LEN-008": {"40": 45, "60": 65},
        }
        by_id = {rule["id"]: rule for rule in self.rules}
        for rule_id, values in expected.items():
            with self.subTest(rule=rule_id):
                self.assertEqual(by_id[rule_id]["source_value_ft"], values)
        # Source reduction is documented per rule where applicable; no fixed 7 ft
        # assertion is made because the 2025 guide varies by configuration.

    def test_near_side_one_lane_rule_does_not_apply_to_two_lane_street(self):
        rule = next(rule for rule in self.rules if rule["id"] == "MBTA-BS-LEN-008")
        context = dict(self.catalog["test_defaults"]["context"])
        context.update({"stop.stop_type": "in-lane", "stop.placement": "near-side", "street.through_lanes": 2})
        self.assertEqual(evaluate_rule(rule, context, {"design.available_length_ft": 45}), "not_applicable")

    def test_condition_unknown_semantics(self):
        values = {"known": True}
        self.assertIsNone(evaluate_condition({"operator": "eq", "field": "missing", "value": True}, values))
        self.assertFalse(
            evaluate_condition(
                {
                    "operator": "all",
                    "conditions": [
                        {"operator": "eq", "field": "known", "value": True},
                        {"operator": "eq", "field": "missing", "value": True},
                    ],
                },
                values,
            )
        )
        self.assertTrue(
            evaluate_condition(
                {
                    "operator": "any",
                    "conditions": [
                        {"operator": "eq", "field": "known", "value": True},
                        {"operator": "eq", "field": "missing", "value": True},
                    ],
                },
                values,
            )
        )

    def test_between_is_inclusive(self):
        condition = {"operator": "between", "field": "gap", "value": [6, 12]}
        self.assertTrue(evaluate_condition(condition, {"gap": 6}))
        self.assertTrue(evaluate_condition(condition, {"gap": 12}))
        self.assertFalse(evaluate_condition(condition, {"gap": 5.9}))
        self.assertFalse(evaluate_condition(condition, {"gap": 12.1}))


if __name__ == "__main__":
    unittest.main()
