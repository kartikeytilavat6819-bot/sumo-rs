"""Standards report seam: the Rust wire report, the bridge, and the browser parser.

The report is produced by `crates/standards_adapter`, forwarded unchanged by
`tools/sumo_bridge`, and validated in `web/src/lib/standards.ts`. This test fails
when either half of that seam is renamed, so a rule outcome the engine can emit
is never silently dropped by the panel.
"""

import re
import sys
import unittest

import harness

WIRE_RS = harness.ROOT / "crates" / "standards_adapter" / "src" / "wire.rs"
STANDARDS_TS = harness.ROOT / "web" / "src" / "lib" / "standards.ts"
BRIDGE_STANDARDS_PY = harness.ROOT / "tools" / "sumo_bridge" / "standards.py"

sys.path.insert(0, str(harness.ROOT / "tools" / "sumo_bridge"))


def camel_case(name):
    head, *rest = name.split("_")
    return head + "".join(part[:1].upper() + part[1:] for part in rest)


def rust_body(source, keyword, name):
    body = re.search(rf"pub {keyword} {name} \{{(.*?)\n\}}", source, re.S)
    if body is None:
        raise AssertionError(f"wire.rs has no `{keyword} {name}`")
    return body.group(1)


def ts_members(source, type_name):
    body = re.search(rf"export type {type_name} =(.*?);", source, re.S)
    if body is None:
        raise AssertionError(f"web/src/lib/standards.ts has no `type {type_name}`")
    return {member.strip().strip("'\"") for member in body.group(1).split("|") if member.strip()}


class StandardsReportContractTest(unittest.TestCase):
    def setUp(self):
        self.wire = WIRE_RS.read_text(encoding="utf8")
        self.ts = STANDARDS_TS.read_text(encoding="utf8")

    def test_report_schema_version_matches_the_browser(self):
        rust = re.search(r"REPORT_SCHEMA_VERSION: u32 = (\d+);", self.wire)
        browser = re.search(r"STANDARDS_SCHEMA_VERSION = (\d+);", self.ts)
        self.assertIsNotNone(rust, "wire.rs has no REPORT_SCHEMA_VERSION")
        self.assertIsNotNone(browser, "standards.ts has no STANDARDS_SCHEMA_VERSION")
        self.assertEqual(int(rust.group(1)), int(browser.group(1)))

    def test_browser_accepts_every_rule_outcome_and_no_other(self):
        engine_names = set(re.findall(r'RuleOutcome::\w+ => "([a-z_]+)"', self.wire))
        self.assertEqual(
            engine_names,
            {"pass", "error", "warning", "exception", "not_applicable", "not_evaluated"},
            "wire.rs outcome names drifted from the rule engine")
        self.assertEqual(ts_members(self.ts, "StandardsOutcome"), engine_names)

    def test_headline_count_fields_match_between_wire_and_panel(self):
        rust = rust_body(self.wire, "struct", "StandardsCounts")
        rust_fields = {camel_case(name) for name in re.findall(r"pub (\w+): usize", rust)}
        ts_count = re.search(r"export interface StandardsCounts \{(.*?)\n\}", self.ts, re.S)
        self.assertIsNotNone(ts_count, "standards.ts has no StandardsCounts interface")
        ts_fields = {
            line.split(":", 1)[0].strip()
            for line in ts_count.group(1).splitlines()
            if ":" in line
        }
        self.assertEqual(ts_fields, rust_fields)

    def test_bridge_forwards_the_schema_version_it_understands(self):
        forwarded = re.search(r"REPORT_SCHEMA_VERSION = (\d+)", BRIDGE_STANDARDS_PY.read_text("utf8"))
        self.assertIsNotNone(forwarded, "tools/sumo_bridge/standards.py has no REPORT_SCHEMA_VERSION")
        rust = re.search(r"REPORT_SCHEMA_VERSION: u32 = (\d+);", self.wire)
        self.assertEqual(int(forwarded.group(1)), int(rust.group(1)))


if __name__ == "__main__":
    unittest.main()
