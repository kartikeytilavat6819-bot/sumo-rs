#!/usr/bin/env python3
"""Validate and evaluate the Massachusetts MUTCD amendment rule catalog.

Standard library only. `schema.json` is the normative shape for tooling; this
script re-checks the same shape plus the cross-field rules a JSON Schema cannot
express (unique ids, severity derived from kind, check/input agreement).

Usage:
    python validate.py                      # validate catalog.json
    python validate.py path/to/catalog.json
    python validate.py --rule MA-MUTCD-3A.04-02A --input normal_line_width_in=6
"""

import argparse
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent

# kind -> severity. A Standard is a requirement, Guidance a recommendation.
SEVERITY_OF_KIND = {
    "standard": "error",
    "guidance": "warning",
    "option": "info",
    "support": "info",
}

CATEGORIES = {"markings", "bus", "signals", "pedestrian", "bicycle"}
OPS = {"eq", "min", "max", "range", "in", "not_in"}


def load_catalog(path):
    with open(path, encoding="utf-8") as fh:
        return json.load(fh)


def _eq(a, b):
    # bool is an int in Python; keep "true" and "1" from comparing equal.
    if isinstance(a, bool) != isinstance(b, bool):
        return False
    return a == b


def validate_catalog(doc):
    """Return a list of human-readable errors. Empty list means valid."""
    errors = []

    for key in ("catalog", "title", "version", "generated", "editions", "rules"):
        if key not in doc:
            errors.append(f"catalog: missing required key {key!r}")
    if errors:
        return errors

    editions = doc["editions"]
    if not isinstance(editions, dict) or not editions:
        errors.append("catalog: editions must be a non-empty object")
        editions = {}

    rules = doc["rules"]
    if not isinstance(rules, list) or not rules:
        errors.append("catalog: rules must be a non-empty array")
        return errors

    seen = set()
    for index, rule in enumerate(rules):
        where = f"rules[{index}]"
        rid = rule.get("id", f"<no id at {where}>")
        errors.extend(_validate_rule(rule, where, editions))
        if rid in seen:
            errors.append(f"{rid}: duplicate rule id")
        seen.add(rid)

    return errors


def _validate_rule(rule, where, editions):
    errors = []
    rid = rule.get("id", "<no id>")

    def bad(msg):
        errors.append(f"{rid}: {msg}")

    required = (
        "id", "category", "section", "paragraph", "heading", "amendment",
        "kind", "severity", "edition", "source_url", "page",
        "applies_to", "inputs", "checks", "paraphrase",
    )
    missing = [k for k in required if k not in rule]
    if missing:
        bad(f"missing required key(s) {', '.join(missing)}")
        return errors

    if not rid.startswith("MA-MUTCD-"):
        bad("id must start with MA-MUTCD-")
    expected_id = f"MA-MUTCD-{rule['section']}-{rule['paragraph']}"
    if rid != expected_id:
        bad(f"id must equal {expected_id} (built from section and paragraph)")

    if rule["category"] not in CATEGORIES:
        bad(f"unknown category {rule['category']!r}")

    if rule["kind"] not in SEVERITY_OF_KIND:
        bad(f"unknown kind {rule['kind']!r}")
    elif rule["severity"] != SEVERITY_OF_KIND[rule["kind"]]:
        bad(
            f"severity {rule['severity']!r} must be "
            f"{SEVERITY_OF_KIND[rule['kind']]!r} for a {rule['kind']}"
        )

    if rule["edition"] not in editions:
        bad(f"unknown edition {rule['edition']!r}")

    url = rule["source_url"]
    if not isinstance(url, str) or not url.startswith("https://"):
        bad("source_url must be an https URL")

    if not str(rule["page"]).strip():
        bad("page must be the printed page label, for example 3-1")

    applies = rule["applies_to"]
    if not isinstance(applies, dict) or not applies.get("road_class"):
        bad("applies_to.road_class must list at least one road class")

    inputs = rule["inputs"]
    if not isinstance(inputs, list) or not inputs:
        bad("inputs must be a non-empty array")
        return errors
    by_name = {}
    for spec in inputs:
        name = spec.get("name")
        if not name:
            bad("input without a name")
            continue
        if name in by_name:
            bad(f"duplicate input {name!r}")
        by_name[name] = spec
        if spec.get("type") == "enum" and not spec.get("values"):
            bad(f"enum input {name!r} must declare values")
        if spec.get("type") not in ("number", "boolean", "string", "enum"):
            bad(f"input {name!r} has unknown type {spec.get('type')!r}")

    checks = rule["checks"]
    if not isinstance(checks, list) or not checks:
        bad("checks must be a non-empty array")
        return errors
    for check in checks:
        op = check.get("op")
        name = check.get("input")
        if op not in OPS:
            bad(f"check on {name!r} uses unknown op {op!r}")
            continue
        if name not in by_name:
            bad(f"check references undeclared input {name!r}")
            continue
        if not check.get("message"):
            bad(f"check on {name!r} needs a message")
        if op in ("in", "not_in"):
            if not isinstance(check.get("value"), list) or not check["value"]:
                bad(f"{op} check on {name!r} needs a non-empty list value")
        elif op == "range":
            if not isinstance(check.get("min"), (int, float)) or not isinstance(
                check.get("max"), (int, float)
            ):
                bad(f"range check on {name!r} needs numeric min and max")
        else:
            if "value" not in check:
                bad(f"{op} check on {name!r} needs a value")
            elif op in ("min", "max") and not isinstance(
                check["value"], (int, float)
            ):
                bad(f"{op} check on {name!r} needs a numeric value")
        if by_name[name].get("type") == "enum" and op in ("eq", "in", "not_in"):
            declared = set(by_name[name].get("values") or [])
            used = check["value"] if isinstance(check["value"], list) else [check["value"]]
            for value in used:
                if value not in declared:
                    bad(f"check value {value!r} is not a declared value of {name!r}")

    paraphrase = rule["paraphrase"]
    if not isinstance(paraphrase, str) or not paraphrase.strip():
        bad("paraphrase must be non-empty")
    elif len(paraphrase) > 400:
        bad("paraphrase exceeds 400 characters; shorten it instead of quoting")

    return errors


def evaluate_rule(rule, inputs):
    """Return (passed, failures). failures is a list of (input_name, message)."""
    failures = []
    for check in rule["checks"]:
        name = check["input"]
        if name not in inputs:
            failures.append((name, f"missing required input {name!r}"))
            continue
        got = inputs[name]
        op = check["op"]
        ok = True
        if op == "eq":
            ok = _eq(got, check["value"])
        elif op == "min":
            ok = isinstance(got, (int, float)) and not isinstance(got, bool) and got >= check["value"]
        elif op == "max":
            ok = isinstance(got, (int, float)) and not isinstance(got, bool) and got <= check["value"]
        elif op == "range":
            ok = (
                isinstance(got, (int, float))
                and not isinstance(got, bool)
                and check["min"] <= got <= check["max"]
            )
        elif op == "in":
            ok = got in check["value"]
        elif op == "not_in":
            ok = got not in check["value"]
        if not ok:
            failures.append((name, check["message"]))
    return (not failures, failures)


def _parse_inputs(pairs, rule):
    """Turn key=value CLI pairs into typed inputs using the rule's declarations."""
    types = {spec["name"]: spec["type"] for spec in rule["inputs"]}
    out = {}
    for pair in pairs:
        if "=" not in pair:
            raise SystemExit(f"--input expects name=value, got {pair!r}")
        name, raw = pair.split("=", 1)
        if name not in types:
            raise SystemExit(f"{rule['id']} has no input {name!r}")
        kind = types[name]
        if kind == "number":
            out[name] = float(raw) if "." in raw else int(raw)
        elif kind == "boolean":
            if raw not in ("true", "false"):
                raise SystemExit(f"{name} expects true or false")
            out[name] = raw == "true"
        else:
            out[name] = raw
    return out


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("catalog", nargs="?", default=str(HERE / "catalog.json"))
    parser.add_argument("--rule", help="evaluate one rule instead of validating")
    parser.add_argument(
        "--input",
        action="append",
        default=[],
        metavar="NAME=VALUE",
        help="input for --rule, repeatable",
    )
    args = parser.parse_args(argv)

    doc = load_catalog(args.catalog)

    if args.rule:
        rules = {r["id"]: r for r in doc["rules"]}
        rule = rules.get(args.rule)
        if rule is None:
            print(f"unknown rule {args.rule}", file=sys.stderr)
            return 2
        inputs = _parse_inputs(args.input, rule)
        passed, failures = evaluate_rule(rule, inputs)
        print(f"{rule['id']} ({rule['severity']}): {'PASS' if passed else 'FAIL'}")
        for name, message in failures:
            print(f"  - {name}: {message}")
        return 0 if passed else 1

    errors = validate_catalog(doc)
    if errors:
        for error in errors:
            print(error, file=sys.stderr)
        print(f"{len(errors)} problem(s) in {args.catalog}", file=sys.stderr)
        return 1
    print(f"{len(doc['rules'])} rules valid in {args.catalog}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
