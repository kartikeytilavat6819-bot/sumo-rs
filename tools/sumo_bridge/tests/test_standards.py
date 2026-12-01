"""Standards endpoint: subprocess bridge, failure codes, HTTP contract."""
import json
import logging
import os
import sys
import tempfile
import unittest

import tornado.testing
import tornado.web

# 4xx responses are part of these tests; don't print an access line for each.
logging.getLogger("tornado.access").setLevel(logging.CRITICAL)

# The bridge modules import each other by bare name, like server.py does.
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

import server  # noqa: E402
import standards  # noqa: E402

REPORT = {
    "schemaVersion": 1,
    "scenario": {"id": "ma-intersection", "revision": 1, "name": "Sample"},
    "counts": {
        "evaluated": 1, "passed": 1, "error": 0, "warning": 0, "exception": 0,
        "notApplicable": 0, "notEvaluated": 0,
    },
    "catalogs": [{
        "id": "mbta", "name": "MBTA bus-stop operations", "version": "2026-11",
        "counts": {
            "evaluated": 1, "passed": 1, "error": 0, "warning": 0, "exception": 0,
            "notApplicable": 0, "notEvaluated": 0,
        },
        "results": [{
            "ruleId": "MBTA-BS-DWELL-001",
            "title": "Dwell zone holds one bus",
            "requirement": "The dwell zone is normally one bus length.",
            "outcome": "pass",
            "severity": "warning",
            "section": "Chapter 4, p. 37",
            "locator": None,
            "applicability": "any scenario",
            "inputs": [{"path": "fleet.bus_length_ft", "value": 40.0}],
            "detail": "Automated check passed.",
            "source": {
                "id": "mbta-bus-stop-design-guide-2025",
                "publisher": "Massachusetts Bay Transportation Authority",
                "title": "Bus Stop Design Guide",
                "edition": "February 2025",
                "revision": None,
                "effectiveOn": None,
                "url": "https://cdn.mbta.com/bus-stop-design-guide.pdf",
            },
        }],
    }],
}

SCENARIO = {
    "schema_version": 1,
    "id": "ma-intersection",
    "revision": 1,
    "name": "Sample",
}


def write_evaluator(directory, body, exit_code=0):
    """A stand-in for standards-eval that runs `body` with stdin read."""
    script = os.path.join(directory, "fake_standards_eval.py")
    with open(script, "w", encoding="utf-8") as handle:
        handle.write("import json, sys, time\n")
        handle.write("document = json.load(sys.stdin)\n")
        handle.write(body)
        handle.write("\nsys.exit(%d)\n" % exit_code)
    return [sys.executable, script]


def echoing_evaluator(directory):
    """Prints REPORT with the scenario id taken from the request document."""
    body = (
        "report = json.loads(%r)\n"
        "report['scenario']['id'] = document['id']\n"
        "sys.stdout.write(json.dumps(report))\n" % (json.dumps(REPORT),)
    )
    return write_evaluator(directory, body)


class EvaluateCallTest(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.mkdtemp(prefix="standards-test-")

    def test_returns_the_report_and_passes_the_scenario_through(self):
        binary = echoing_evaluator(self.directory)
        report = standards.evaluate(SCENARIO, binary)
        self.assertEqual(report["schemaVersion"], 1)
        self.assertEqual(report["scenario"]["id"], "ma-intersection")
        self.assertEqual(
            [catalog["id"] for catalog in report["catalogs"]], ["mbta"])

    def test_missing_evaluator_is_reported_as_unavailable(self):
        with self.assertRaises(standards.StandardsError) as caught:
            standards.evaluate(SCENARIO, None)
        self.assertEqual(caught.exception.code, "standards_unavailable")

    def test_non_object_scenario_is_refused_before_the_subprocess(self):
        with self.assertRaises(standards.StandardsError) as caught:
            standards.evaluate(["not", "a", "document"], echoing_evaluator(self.directory))
        self.assertEqual(caught.exception.code, "invalid_scenario")

    def test_error_json_from_the_evaluator_keeps_its_code(self):
        binary = write_evaluator(
            self.directory,
            "sys.stdout.write(json.dumps({'error': {'code': 'invalid_scenario', "
            "'message': 'revision must be greater than zero'}}))",
            exit_code=1)
        with self.assertRaises(standards.StandardsError) as caught:
            standards.evaluate(SCENARIO, binary)
        self.assertEqual(caught.exception.code, "invalid_scenario")
        self.assertIn("revision", caught.exception.message)

    def test_a_newer_report_contract_is_refused(self):
        binary = write_evaluator(
            self.directory,
            "sys.stdout.write(json.dumps({'schemaVersion': 2}))")
        with self.assertRaises(standards.StandardsError) as caught:
            standards.evaluate(SCENARIO, binary)
        self.assertEqual(caught.exception.code, "unsupported_schema_version")

    def test_non_json_output_is_reported_as_a_failed_evaluation(self):
        binary = write_evaluator(self.directory, "sys.stdout.write('not json')")
        with self.assertRaises(standards.StandardsError) as caught:
            standards.evaluate(SCENARIO, binary)
        self.assertEqual(caught.exception.code, "standards_failed")

    def test_a_hung_evaluator_times_out(self):
        binary = write_evaluator(self.directory, "time.sleep(5)")
        with self.assertRaises(standards.StandardsError) as caught:
            standards.evaluate(SCENARIO, binary, timeout=0.2)
        self.assertEqual(caught.exception.code, "standards_timeout")


def make_bridge(scenario=SCENARIO, binary=None):
    """A Bridge without a session: only the standards path is exercised."""
    bridge = server.Bridge.__new__(server.Bridge)
    bridge.scenario = scenario
    bridge.standards_bin = binary
    return bridge


class StandardsEndpointTest(tornado.testing.AsyncHTTPTestCase):
    def setUp(self):
        self.directory = tempfile.mkdtemp(prefix="standards-http-test-")
        self.bridge = make_bridge(binary=echoing_evaluator(self.directory))
        super().setUp()

    def get_app(self):
        return tornado.web.Application(
            [(r"/standards", server.StandardsHandler, {"bridge": self.bridge})])

    def test_get_evaluates_the_active_scenario(self):
        response = self.fetch("/standards")
        self.assertEqual(response.code, 200)
        self.assertEqual(response.headers["Access-Control-Allow-Origin"], "*")
        payload = json.loads(response.body)
        self.assertEqual(payload["counts"]["evaluated"], 1)
        self.assertEqual(
            payload["catalogs"][0]["results"][0]["source"]["publisher"],
            "Massachusetts Bay Transportation Authority")

    def test_post_evaluates_the_supplied_scenario(self):
        document = dict(SCENARIO, id="experiment-7")
        response = self.fetch(
            "/standards", method="POST", body=json.dumps({"scenario": document}),
            headers={"Content-Type": "application/json"})
        self.assertEqual(response.code, 200)
        self.assertEqual(json.loads(response.body)["scenario"]["id"], "experiment-7")

    def test_post_rejects_a_non_object_body(self):
        response = self.fetch(
            "/standards", method="POST", body=json.dumps([1, 2, 3]),
            headers={"Content-Type": "application/json"})
        self.assertEqual(response.code, 400)
        self.assertEqual(json.loads(response.body)["error"]["code"], "invalid_scenario")

    def test_bad_json_is_refused(self):
        response = self.fetch("/standards", method="POST", body="{not json")
        self.assertEqual(response.code, 400)
        self.assertEqual(json.loads(response.body)["error"]["code"], "bad_json")

    def test_an_unconfigured_evaluator_is_503(self):
        self.bridge.standards_bin = None
        response = self.fetch("/standards")
        self.assertEqual(response.code, 503)
        self.assertEqual(
            json.loads(response.body)["error"]["code"], "standards_unavailable")


class NoActiveScenarioTest(tornado.testing.AsyncHTTPTestCase):
    def get_app(self):
        return tornado.web.Application(
            [(r"/standards", server.StandardsHandler, {"bridge": make_bridge(None, None)})])

    def test_get_without_a_scenario_is_409(self):
        response = self.fetch("/standards")
        self.assertEqual(response.code, 409)
        self.assertEqual(json.loads(response.body)["error"]["code"], "no_active_scenario")


if __name__ == "__main__":
    unittest.main()
