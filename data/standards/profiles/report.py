"""Validate and report the nationwide standards-profile registry.

registry.json is data; schema.json is its contract. This script re-runs that
contract with the standard library (so the check works without third-party
packages) and then applies the cross-record rules a per-record schema cannot
express: the exact 51 jurisdictions, sorted order, status/source consistency,
and staleness.

Usage:
  python data/standards/profiles/report.py             # human report
  python data/standards/profiles/report.py --check     # exit 1 on any problem
  python data/standards/profiles/report.py --self-test # run validator self-checks
"""
import argparse
import datetime
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REGISTRY = os.path.join(HERE, "registry.json")
SCHEMA = os.path.join(HERE, "schema.json")

# USPS codes and names, the fixed universe of the registry.
STATES = {
    "AL": "Alabama", "AK": "Alaska", "AZ": "Arizona", "AR": "Arkansas",
    "CA": "California", "CO": "Colorado", "CT": "Connecticut", "DE": "Delaware",
    "DC": "District of Columbia", "FL": "Florida", "GA": "Georgia", "HI": "Hawaii",
    "ID": "Idaho", "IL": "Illinois", "IN": "Indiana", "IA": "Iowa",
    "KS": "Kansas", "KY": "Kentucky", "LA": "Louisiana", "ME": "Maine",
    "MD": "Maryland", "MA": "Massachusetts", "MI": "Michigan", "MN": "Minnesota",
    "MS": "Mississippi", "MO": "Missouri", "MT": "Montana", "NE": "Nebraska",
    "NV": "Nevada", "NH": "New Hampshire", "NJ": "New Jersey", "NM": "New Mexico",
    "NY": "New York", "NC": "North Carolina", "ND": "North Dakota", "OH": "Ohio",
    "OK": "Oklahoma", "OR": "Oregon", "PA": "Pennsylvania", "RI": "Rhode Island",
    "SC": "South Carolina", "SD": "South Dakota", "TN": "Tennessee", "TX": "Texas",
    "UT": "Utah", "VT": "Vermont", "VA": "Virginia", "WA": "Washington",
    "WV": "West Virginia", "WI": "Wisconsin", "WY": "Wyoming",
}

SOURCE_FIELDS = ("state_supplement_url", "dot_design_manual_url", "transit_agency_source")
SOURCE_SHORT = {"state_supplement_url": "supplement", "dot_design_manual_url": "design manual",
                "transit_agency_source": "transit"}
STATUSES = ("verified", "recorded_unchecked", "unverified")
SUPPORTED = {"$schema", "$id", "title", "description", "$defs", "$ref", "anyOf", "type",
             "enum", "pattern", "minLength", "maxLength", "minItems", "maxItems", "minimum",
             "maximum", "items", "properties", "required", "additionalProperties", "format"}


def _is_type(value, name):
    if name == "object":
        return isinstance(value, dict)
    if name == "array":
        return isinstance(value, list)
    if name == "string":
        return isinstance(value, str)
    if name == "integer":
        return isinstance(value, int) and not isinstance(value, bool)
    if name == "number":
        return isinstance(value, (int, float)) and not isinstance(value, bool)
    if name == "boolean":
        return isinstance(value, bool)
    if name == "null":
        return value is None
    raise ValueError("unsupported JSON Schema type: %r" % (name,))


def validate(value, schema, root, path="$"):
    """Return a list of errors for `value` against the JSON Schema subset used here.

    Unknown keywords raise, so editing schema.json cannot silently weaken the check.
    """
    unknown = set(schema) - SUPPORTED
    if unknown:
        raise ValueError("%s: validator does not implement %s" % (path, ", ".join(sorted(unknown))))

    if "$ref" in schema:
        ref = schema["$ref"]
        if not ref.startswith("#/$defs/"):
            raise ValueError("%s: only local $defs refs are supported, got %r" % (path, ref))
        return validate(value, root["$defs"][ref.split("/")[-1]], root, path)

    if "anyOf" in schema:
        attempts = [validate(value, sub, root, path) for sub in schema["anyOf"]]
        if any(not errs for errs in attempts):
            return []
        kinds = []
        for sub in schema["anyOf"]:
            if "$ref" in sub:
                kinds.append(sub["$ref"].split("/")[-1])
            else:
                kinds.append(sub.get("type", "value") if isinstance(sub.get("type"), str) else "value")
        got = "null" if value is None else type(value).__name__
        return ["%s: expected %s, got %s" % (path, " or ".join(kinds), got)]

    errors = []
    expected = schema.get("type")
    if expected is not None:
        names = expected if isinstance(expected, list) else [expected]
        if not any(_is_type(value, n) for n in names):
            return ["%s: expected %s, got %s" % (path, " or ".join(names), type(value).__name__)]

    if "enum" in schema and value not in schema["enum"]:
        errors.append("%s: %r is not one of %s" % (path, value, schema["enum"]))

    if isinstance(value, str):
        if "minLength" in schema and len(value) < schema["minLength"]:
            errors.append("%s: shorter than %d characters" % (path, schema["minLength"]))
        if "maxLength" in schema and len(value) > schema["maxLength"]:
            errors.append("%s: longer than %d characters" % (path, schema["maxLength"]))
        if "pattern" in schema and not re.search(schema["pattern"], value):
            errors.append("%s: %r does not match %s" % (path, value, schema["pattern"]))
        if schema.get("format") == "date":
            try:
                datetime.date.fromisoformat(value)
            except ValueError:
                errors.append("%s: %r is not a calendar date" % (path, value))

    if isinstance(value, (int, float)) and not isinstance(value, bool):
        if "minimum" in schema and value < schema["minimum"]:
            errors.append("%s: below minimum %s" % (path, schema["minimum"]))
        if "maximum" in schema and value > schema["maximum"]:
            errors.append("%s: above maximum %s" % (path, schema["maximum"]))

    if isinstance(value, list):
        if "minItems" in schema and len(value) < schema["minItems"]:
            errors.append("%s: needs at least %d items, has %d" % (path, schema["minItems"], len(value)))
        if "maxItems" in schema and len(value) > schema["maxItems"]:
            errors.append("%s: allows at most %d items, has %d" % (path, schema["maxItems"], len(value)))
        if "items" in schema:
            for i, item in enumerate(value):
                errors += validate(item, schema["items"], root, "%s[%d]" % (path, i))

    if isinstance(value, dict):
        for field in schema.get("required", []):
            if field not in value:
                errors.append("%s: missing required field %r" % (path, field))
        props = schema.get("properties", {})
        for field, sub in props.items():
            if field in value:
                errors += validate(value[field], sub, root, "%s.%s" % (path, field))
        if schema.get("additionalProperties") is False:
            for field in sorted(set(value) - set(props)):
                errors.append("%s: unknown field %r" % (path, field))

    return errors


def check_registry(doc, today):
    """Cross-record rules the schema cannot express. Returns (errors, warnings)."""
    errors, warnings = [], []
    records = doc["records"]
    today_s = today
    today = datetime.date.fromisoformat(today)

    codes = [r["state_code"] for r in records]
    for code in sorted(set(STATES) - set(codes)):
        errors.append("records: missing jurisdiction %s (%s)" % (code, STATES[code]))
    for code in sorted(set(codes) - set(STATES)):
        errors.append("records: %s is not a US state or DC" % (code,))
    dupes = sorted({c for c in codes if codes.count(c) > 1})
    if dupes:
        errors.append("records: duplicate state_code %s" % (", ".join(dupes),))
    if [r["state"] for r in records] != sorted(r["state"] for r in records):
        errors.append("records: not sorted by state name (keeps diffs readable)")
    if doc["federal_baseline"]["checked_on"] > today_s:
        errors.append("federal_baseline.checked_on is in the future")
    if doc["updated"] > today_s:
        errors.append("updated is in the future")

    for r in records:
        who = r["state_code"]
        if r["profile_id"] != "us-" + who.lower():
            errors.append("%s: profile_id should be %r" % (who, "us-" + who.lower()))
        expected_name = STATES.get(who)
        if expected_name is not None and r["state"] != expected_name:
            errors.append("%s: state should be %r" % (who, expected_name))

        filled = [f for f in SOURCE_FIELDS if r[f] is not None]
        status = r["verification_status"]
        if status not in STATUSES:
            errors.append("%s: unknown verification_status %r" % (who, status))
        elif status == "unverified":
            if filled:
                errors.append("%s: unverified record must not carry sources (%s)"
                              % (who, ", ".join(filled)))
            if r["reviewer"] or r["last_checked"]:
                errors.append("%s: unverified record must not claim a reviewer or check date" % who)
            if r["federal_mutcd_edition"] or r["effective_date"]:
                errors.append("%s: unverified record must not assert an edition or effective date" % who)
        elif status == "recorded_unchecked":
            if not filled:
                errors.append("%s: recorded_unchecked needs at least one source" % who)
            if not r["notes"]:
                errors.append("%s: recorded_unchecked needs notes saying who recorded the URLs and what "
                              "is still unconfirmed" % who)
            if r["reviewer"] and not r["last_checked"]:
                errors.append("%s: a named reviewer needs last_checked" % who)
            if r["last_checked"] and not r["reviewer"]:
                errors.append("%s: last_checked needs a named reviewer" % who)
        elif status == "verified":
            if len(filled) != len(SOURCE_FIELDS):
                errors.append("%s: verified needs all of supplement, design manual and transit sources"
                              % who)
            if not r["reviewer"]:
                errors.append("%s: verified needs a named human reviewer" % who)
            if not r["last_checked"]:
                errors.append("%s: verified needs last_checked" % who)

        for field in ("effective_date", "last_checked"):
            if r[field] and r[field] > today_s:
                errors.append("%s: %s is in the future" % (who, field))

        limit = today - datetime.timedelta(days=doc["verification_policy"]["staleness_days"])
        if status == "verified" and r["last_checked"] < limit.isoformat():
            warnings.append("%s: last checked %s, older than %d days; re-check"
                            % (who, r["last_checked"], doc["verification_policy"]["staleness_days"]))
    return errors, warnings


def missing_for(record):
    fields = [SOURCE_SHORT[f] for f in SOURCE_FIELDS if record[f] is None]
    if record["federal_mutcd_edition"] is None:
        fields.append("federal edition")
    if record["effective_date"] is None:
        fields.append("effective date")
    return fields


def build_report(doc, errors, warnings):
    lines = []
    fb = doc["federal_baseline"]
    lines.append("Registry: %s (schema %s, updated %s)"
                 % (os.path.relpath(REGISTRY), doc["schema_version"], doc["updated"]))
    lines.append("Federal baseline: %s, published %s" % (fb["edition"], fb["published"]))
    lines.append("No record asserts a state's current adoption status; see verification_policy.")
    lines.append("")

    counts = {s: 0 for s in STATUSES}
    for r in doc["records"]:
        counts[r["verification_status"]] += 1
    lines.append("%d records: %s"
                 % (len(doc["records"]), " | ".join("%s %d" % (s, counts[s]) for s in STATUSES)))
    lines.append("")

    backlog = [r for r in doc["records"] if r["verification_status"] != "verified"]
    if backlog:
        lines.append("Work queue (%d not verified):" % len(backlog))
        partial = [r for r in backlog if r["verification_status"] == "recorded_unchecked"]
        empty = [r for r in backlog if r["verification_status"] == "unverified"]
        for r in partial:
            lines.append("  %s  %-19s missing: %s"
                         % (r["state_code"], r["verification_status"], ", ".join(missing_for(r))))
        if empty:
            lines.append("  no data recorded (%d): %s"
                         % (len(empty), " ".join(r["state_code"] for r in empty)))
        lines.append("")

    hosts = sorted({re.sub(r"^https://([^/]+).*$", r"\1", u) for r in doc["records"]
                    for u in [r[f]["url"] if isinstance(r[f], dict) else r[f] for f in SOURCE_FIELDS]
                    if u})
    if hosts:
        lines.append("Source hosts in use: %s" % ", ".join(hosts))
        lines.append("")

    for w in warnings:
        lines.append("warning: %s" % w)
    for e in errors:
        lines.append("error: %s" % e)
    if not errors:
        lines.append("schema and registry checks: ok")
    if warnings:
        lines.append("%d warning(s)" % len(warnings))
    return "\n".join(lines)


def load():
    with open(SCHEMA, encoding="utf8") as f:
        schema = json.load(f)
    with open(REGISTRY, encoding="utf8") as f:
        doc = json.load(f)
    return schema, doc


def self_test():
    """A few fixtures so the validator's own bugs show up without touching the registry."""
    schema, doc = load()
    today = doc["updated"]
    base_records = [dict(r) for r in doc["records"]]

    def fixture(**overrides):
        d = json.loads(json.dumps(doc))
        d["records"] = [dict(r) for r in base_records]
        if overrides:
            d["records"][0].update(overrides)
        return d

    def errs(instance):
        e = validate(instance, schema, schema)
        if not e:
            e, _ = check_registry(instance, today)
        return e

    assert not errs(fixture()), "the shipped registry must validate"
    assert any("missing required field" in e for e in errs(_drop(fixture(), "reviewer"))), \
        "dropping a required field must fail"
    assert any("expected" in e for e in errs(fixture(transit_agency_source=5))), \
        "a wrong type must fail"
    assert any("is not a US state or DC" in e for e in errs(fixture(state_code="ZZ"))), \
        "an unknown jurisdiction must fail"
    assert any("must not carry sources" in e for e in
               errs(fixture(state_supplement_url="https://example.gov/x"))), \
        "unverified records must not carry sources"
    assert any("named human reviewer" in e for e in errs(fixture(
        verification_status="verified",
        reviewer=None,
        last_checked="2026-01-01",
        state_supplement_url="https://example.gov/a",
        dot_design_manual_url="https://example.gov/b",
        transit_agency_source={"agency": "X", "url": "https://example.gov/c"},
    ))), "verified without a reviewer must fail"
    assert any("in the future" in e for e in errs(fixture(last_checked="2999-01-01", reviewer="someone"))), \
        "future dates must fail"
    assert any("at least 51 items" in e or "at most 51 items" in e or "missing jurisdiction" in e
               for e in errs(_resize(fixture(), 50))), "a missing state must fail"

    assert not any(e for e in validate({"a": 1}, {"type": "object", "required": ["a"]}, {})), \
        "minimal object should pass"
    assert any("does not match" in e for e in
               validate("not-a-date", schema["$defs"]["date"], schema)), "format date must be enforced"
    try:
        validate(1, {"type": "integer", "uniqueItems": True}, {})
    except ValueError as exc:
        assert "uniqueItems" in str(exc)
    else:
        raise AssertionError("unknown schema keywords must raise")
    print("self-test: ok")


def _drop(doc, field):
    del doc["records"][0][field]
    return doc


def _resize(doc, n):
    doc["records"] = doc["records"][:n]
    return doc


def main():
    parser = argparse.ArgumentParser(description="Validate and report the standards-profile registry.")
    parser.add_argument("--check", action="store_true", help="exit 1 when validation finds problems")
    parser.add_argument("--self-test", action="store_true", help="run validator self-checks")
    parser.add_argument("--today", default=datetime.date.today().isoformat(),
                        help="date used for future/staleness checks (default: today)")
    args = parser.parse_args()

    if args.self_test:
        self_test()
        return 0

    schema, doc = load()
    errors = validate(doc, schema, schema)
    more_errors, warnings = check_registry(doc, args.today)
    errors += more_errors
    print(build_report(doc, errors, warnings))
    if args.check and errors:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
