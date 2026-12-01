#!/usr/bin/env python3
"""Validate the Massachusetts design rule catalog and run its fixtures.

Mirrors the rule semantics of crates/standards (schema version 1) so the
catalog can be checked without building the Rust workspace:

  * applicability false  -> not_applicable
  * applicability unknown -> not_evaluated
  * exception true       -> exception
  * automatic check true -> passed, false -> violation/warning by severity
  * manual check         -> not_evaluated
  * any unknown input    -> not_evaluated, never a silent pass

Run from the repository root:  python data/standards/ma-design/tools/validate.py
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PROFILE = ROOT / "profile.json"
CONTEXT_SCHEMA = ROOT / "context.schema.json"
FIXTURES = ROOT / "tests" / "fixtures.json"

SCHEMA_VERSION = 1
OUTCOMES = {"passed", "violation", "warning", "exception", "not_applicable", "not_evaluated"}
SEVERITIES = {"error", "warning"}
OPERATORS = {"eq", "ne", "lt", "lte", "gt", "gte"}
PREDICATE_KINDS = {"always", "never", "exists", "compare", "in", "all", "any", "not"}
RULE_ID = re.compile(r"^MA-[A-Z]+-\d{3}$")
LEGACY_SOURCE = "massdot-pddg-ch5-2006"

failures: list[str] = []


def fail(message: str) -> None:
    failures.append(message)


# --------------------------------------------------------------------------- #
# Predicate evaluation (three-valued, as in crates/standards/src/engine.rs)
# --------------------------------------------------------------------------- #

def lookup(context, path):
    value = context
    for component in path.split("."):
        if isinstance(value, dict):
            if component not in value:
                return (False, None)
            value = value[component]
        elif isinstance(value, list):
            try:
                index = int(component)
            except ValueError:
                return (False, None)
            if index < 0 or index >= len(value):
                return (False, None)
            value = value[index]
        else:
            return (False, None)
    return (True, value)


def values_equal(left, right) -> bool:
    if isinstance(left, bool) or isinstance(right, bool):
        return isinstance(left, bool) and isinstance(right, bool) and left == right
    if isinstance(left, (int, float)) and isinstance(right, (int, float)):
        return float(left) == float(right)
    if left is None or right is None:
        return left is None and right is None
    if isinstance(left, str) and isinstance(right, str):
        return left == right
    return left == right


def compare(actual, operator, expected):
    if operator == "eq":
        return values_equal(actual, expected)
    if operator == "ne":
        return not values_equal(actual, expected)
    if isinstance(actual, bool) or isinstance(expected, bool):
        return None
    if not isinstance(actual, (int, float)) or not isinstance(expected, (int, float)):
        return None
    if operator == "lt":
        return actual < expected
    if operator == "lte":
        return actual <= expected
    if operator == "gt":
        return actual > expected
    if operator == "gte":
        return actual >= expected
    raise AssertionError(operator)


def evaluate_predicate(predicate, context):
    kind = predicate["kind"]
    if kind == "always":
        return True
    if kind == "never":
        return False
    if kind == "exists":
        return lookup(context, predicate["field"])[0]
    if kind == "compare":
        found, actual = lookup(context, predicate["field"])
        if not found:
            return None
        return compare(actual, predicate["operator"], predicate["value"])
    if kind == "in":
        found, actual = lookup(context, predicate["field"])
        if not found:
            return None
        return any(values_equal(actual, candidate) for candidate in predicate["values"])
    if kind == "all":
        unknown = False
        for child in predicate["predicates"]:
            result = evaluate_predicate(child, context)
            if result is False:
                return False
            if result is None:
                unknown = True
        return None if unknown else True
    if kind == "any":
        unknown = False
        for child in predicate["predicates"]:
            result = evaluate_predicate(child, context)
            if result is True:
                return True
            if result is None:
                unknown = True
        return None if unknown else False
    if kind == "not":
        result = evaluate_predicate(predicate["predicate"], context)
        return None if result is None else not result
    raise AssertionError(kind)


def evaluate_rule(rule, context) -> str:
    applicability = evaluate_predicate(rule["applicability"], context)
    if applicability is False:
        return "not_applicable"
    if applicability is None:
        return "not_evaluated"

    exception_unknown = False
    for exception in rule.get("exceptions", []):
        result = evaluate_predicate(exception["when"], context)
        if result is True:
            return "exception"
        if result is None:
            exception_unknown = True
    if exception_unknown:
        return "not_evaluated"

    check = rule["check"]
    if check["kind"] == "manual":
        return "not_evaluated"
    result = evaluate_predicate(check["predicate"], context)
    if result is True:
        return "passed"
    if result is False:
        return "violation" if rule["severity"] == "error" else "warning"
    return "not_evaluated"


# --------------------------------------------------------------------------- #
# Structural validation (as in crates/standards/src/engine.rs::validate)
# --------------------------------------------------------------------------- #

def validate_predicate(rule_id, predicate, where):
    kind = predicate.get("kind")
    if kind not in PREDICATE_KINDS:
        fail(f"{rule_id}: {where} has unknown predicate kind {kind!r}")
        return
    if kind in ("exists", "compare", "in"):
        field = predicate.get("field")
        if not isinstance(field, str) or not field.strip():
            fail(f"{rule_id}: {where} has an empty field path")
    if kind == "compare":
        if predicate.get("operator") not in OPERATORS:
            fail(f"{rule_id}: {where} has unknown operator {predicate.get('operator')!r}")
        if "value" not in predicate:
            fail(f"{rule_id}: {where} compare has no value")
    if kind == "in":
        values = predicate.get("values")
        if not isinstance(values, list) or not values:
            fail(f"{rule_id}: {where} membership list is empty")
    if kind in ("all", "any"):
        children = predicate.get("predicates")
        if not isinstance(children, list) or not children:
            fail(f"{rule_id}: {where} has no child predicates")
            return
        for index, child in enumerate(children):
            validate_predicate(rule_id, child, f"{where}[{index}]")
    if kind == "not":
        child = predicate.get("predicate")
        if not isinstance(child, dict):
            fail(f"{rule_id}: {where} has no nested predicate")
            return
        validate_predicate(rule_id, child, f"{where}.not")


def collect_rule_fields(rule):
    fields = []

    def walk(predicate):
        if predicate["kind"] in ("exists", "compare", "in"):
            fields.append(predicate["field"])
        for child in predicate.get("predicates", []):
            walk(child)
        if "predicate" in predicate:
            walk(predicate["predicate"])

    walk(rule["applicability"])
    for exception in rule.get("exceptions", []):
        walk(exception["when"])
    if rule["check"]["kind"] == "automatic":
        walk(rule["check"]["predicate"])
    return fields


def schema_paths(schema):
    paths = set()

    def walk(node, prefix):
        for name, child in node.get("properties", {}).items():
            path = f"{prefix}{name}"
            paths.add(path)
            if "properties" in child:
                walk(child, path + ".")

    walk(schema, "")
    return paths


def validate_profile(profile, context_paths):
    if profile.get("schema_version") != SCHEMA_VERSION:
        fail(f"profile schema_version is {profile.get('schema_version')!r}, expected {SCHEMA_VERSION}")
    for field in ("id", "name", "jurisdiction", "version"):
        if not str(profile.get(field, "")).strip():
            fail(f"profile has an empty {field}")

    sources = {}
    for source in profile["sources"]:
        source_id = source["id"]
        if source_id in sources:
            fail(f"duplicate source id {source_id}")
        sources[source_id] = source
        for field in ("publisher", "title", "url"):
            if not str(source.get(field, "")).strip():
                fail(f"source {source_id} has an empty {field}")
        if not str(source.get("version", {}).get("edition", "")).strip():
            fail(f"source {source_id} has an empty edition")
        # Hard rule from PRODUCT_SWARM.md: no AASHTO publication text ingested.
        if "aashto" in source["publisher"].lower() or "aashto" in source["title"].lower():
            fail(f"source {source_id} is an AASHTO publication; AASHTO text must not be ingested")

    seen = set()
    cited = set()
    for rule in profile["rules"]:
        rule_id = rule["id"]
        if not RULE_ID.match(rule_id):
            fail(f"rule id {rule_id} does not match MA-<GROUP>-<NNN>")
        if rule_id in seen:
            fail(f"duplicate rule id {rule_id}")
        seen.add(rule_id)

        for field in ("title", "requirement"):
            if not str(rule.get(field, "")).strip():
                fail(f"{rule_id} has an empty {field}")

        citation = rule["citation"]
        source_id = citation.get("source_id", "")
        if source_id not in sources:
            fail(f"{rule_id} cites unknown source {source_id!r}")
        cited.add(source_id)
        if not str(citation.get("section", "")).strip():
            fail(f"{rule_id} has an empty citation section")

        if rule["severity"] not in SEVERITIES:
            fail(f"{rule_id} has invalid severity {rule['severity']!r}")

        if source_id == LEGACY_SOURCE:
            if rule["severity"] != "warning":
                fail(f"{rule_id} is legacy guidance and must be severity warning")
            if not rule_id.startswith("MA-LEG-"):
                fail(f"{rule_id} cites the legacy 2006 source but is not in the MA-LEG group")
            if "legacy" not in rule["requirement"].lower():
                fail(f"{rule_id} cites legacy guidance but its requirement text does not say so")
        elif rule_id.startswith("MA-LEG-"):
            fail(f"{rule_id} is a legacy rule but does not cite {LEGACY_SOURCE}")

        validate_predicate(rule_id, rule["applicability"], "applicability")
        for index, exception in enumerate(rule.get("exceptions", [])):
            if not str(exception.get("reason", "")).strip():
                fail(f"{rule_id}: exception {index} has no reason")
            validate_predicate(rule_id, exception["when"], f"exceptions[{index}]")
        check = rule["check"]
        if check["kind"] == "automatic":
            validate_predicate(rule_id, check["predicate"], "check")
        elif check["kind"] == "manual":
            if not str(check.get("reason", "")).strip():
                fail(f"{rule_id}: manual check has no reason")
        else:
            fail(f"{rule_id}: unknown check kind {check['kind']!r}")

        for field in collect_rule_fields(rule):
            if field not in context_paths:
                fail(f"{rule_id} reads {field!r}, which is not documented in context.schema.json")

    for source_id in sources:
        if source_id not in cited:
            fail(f"source {source_id} is not cited by any rule")

    expected_legacy = sorted(r["id"] for r in profile["rules"] if r["citation"]["source_id"] == LEGACY_SOURCE)
    if not expected_legacy:
        fail("no legacy rules found; Chapter 5 (2006) content must be marked legacy")


# --------------------------------------------------------------------------- #
# Fixtures
# --------------------------------------------------------------------------- #

def set_path(context, path, value):
    parts = path.split(".")
    node = context
    for part in parts[:-1]:
        if part not in node:
            raise KeyError(f"fixture path {path!r} does not exist in the base context")
        node = node[part]
    if parts[-1] not in node:
        raise KeyError(f"fixture path {path!r} does not exist in the base context")
    node[parts[-1]] = value


def unset_path(context, path):
    parts = path.split(".")
    node = context
    for part in parts[:-1]:
        if part not in node:
            raise KeyError(f"fixture path {path!r} does not exist in the base context")
        node = node[part]
    if parts[-1] not in node:
        raise KeyError(f"fixture path {path!r} does not exist in the base context")
    del node[parts[-1]]


def run_fixtures(profile, fixtures):
    rules = {rule["id"]: rule for rule in profile["rules"]}
    covered: dict[str, set[str]] = {rule_id: set() for rule_id in rules}

    for case in fixtures["cases"]:
        name = case["name"]
        context = json.loads(json.dumps(fixtures["base"]))
        try:
            for path, value in case.get("set", {}).items():
                set_path(context, path, value)
            for path in case.get("unset", []):
                unset_path(context, path)
        except KeyError as error:
            fail(f"fixture {name}: {error.args[0]}")
            continue

        for rule_id, expected in case["expect"].items():
            rule = rules.get(rule_id)
            if rule is None:
                fail(f"fixture {name}: unknown rule {rule_id}")
                continue
            if expected not in OUTCOMES:
                fail(f"fixture {name}: unknown outcome {expected!r}")
                continue
            actual = evaluate_rule(rule, context)
            if actual != expected:
                fail(f"fixture {name}: {rule_id} expected {expected}, got {actual}")
            covered[rule_id].add(actual)

    for rule_id, rule in rules.items():
        outcomes = covered[rule_id]
        if not outcomes:
            fail(f"rule {rule_id} has no fixture")
            continue
        if rule["check"]["kind"] == "manual":
            if "not_evaluated" not in outcomes:
                fail(f"manual rule {rule_id} has no not_evaluated fixture")
            continue
        if "passed" not in outcomes:
            fail(f"rule {rule_id} has no passing fixture")
        if not outcomes & {"violation", "warning", "exception", "not_evaluated"}:
            fail(f"rule {rule_id} has no failing or unknown-input fixture")


def main() -> int:
    profile = json.loads(PROFILE.read_text(encoding="utf-8"))
    context_schema = json.loads(CONTEXT_SCHEMA.read_text(encoding="utf-8"))
    fixtures = json.loads(FIXTURES.read_text(encoding="utf-8"))

    validate_profile(profile, schema_paths(context_schema))
    run_fixtures(profile, fixtures)

    automatic = sum(1 for rule in profile["rules"] if rule["check"]["kind"] == "automatic")
    manual = len(profile["rules"]) - automatic
    legacy = sum(1 for rule in profile["rules"] if rule["citation"]["source_id"] == LEGACY_SOURCE)

    if failures:
        print(f"FAILED: {len(failures)} problem(s)")
        for message in failures:
            print(f"  - {message}")
        return 1

    print(
        f"OK: {len(profile['rules'])} rules ({automatic} automatic, {manual} manual, "
        f"{legacy} legacy), {len(profile['sources'])} sources, "
        f"{len(fixtures['cases'])} fixtures"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
