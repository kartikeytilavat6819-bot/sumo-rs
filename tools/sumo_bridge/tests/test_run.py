"""Run/edit loop: scenario validation, GET /scenario and POST /run (rebuild + restart)."""
import copy
import json
import logging
import os
import sys
import tempfile
import unittest
from unittest import mock

import tornado.testing
import tornado.web

logging.getLogger("tornado.access").setLevel(logging.CRITICAL)
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

import scenario  # noqa: E402
import server  # noqa: E402

SAMPLE = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                      "samples", "ma-intersection.json")


def sample():
    with open(SAMPLE, "r", encoding="utf-8") as handle:
        return json.load(handle)


def paths(issues):
    return [issue["path"] for issue in issues]


class ValidateScenarioTest(unittest.TestCase):
    def test_the_bundled_sample_is_valid(self):
        self.assertEqual(scenario.validate_scenario(sample()), [])

    def test_non_object_is_one_issue(self):
        self.assertEqual(paths(scenario.validate_scenario([])), [""])

    def test_zero_width_and_volume_are_rejected_with_paths(self):
        document = sample()
        document["road"]["edges"][1]["lanes"][0]["width_m"] = 0
        document["demand"]["flows"][2]["count"] = -5
        self.assertEqual(paths(scenario.validate_scenario(document)),
                         ["road.edges[1].lanes[0].width_m", "demand.flows[2].count"])

    def test_ids_that_would_break_the_xml_are_rejected(self):
        document = sample()
        document["road"]["edges"][0]["id"] = 'x" from="evil'
        self.assertIn("road.edges[0].id", paths(scenario.validate_scenario(document)))

    def test_references_must_resolve(self):
        document = sample()
        document["demand"]["flows"][0]["origin_edge"] = "nowhere"
        document["signals"]["plans"][0]["node_id"] = "nowhere"
        self.assertEqual(paths(scenario.validate_scenario(document)),
                         ["demand.flows[0].origin_edge", "signals.plans[0].node_id"])

    def test_run_window_and_revision(self):
        document = sample()
        document["revision"] = 0
        document["simulation"]["end_s"] = document["simulation"]["begin_s"]
        document["simulation"]["step_s"] = True
        self.assertEqual(paths(scenario.validate_scenario(document)),
                         ["revision", "simulation.end_s", "simulation.step_s"])

    def test_bike_facility_and_buffer_are_validated(self):
        document = sample()
        bike = document["road"]["edges"][0]["lanes"][0]
        bike.update(use="bicycle", width_m=1.8, facility="buffered", buffer_width_m=0.6)
        self.assertEqual(scenario.validate_scenario(document), [])
        # A buffer wider than the lane it buffers.
        bike["buffer_width_m"] = 2.0
        self.assertEqual(paths(scenario.validate_scenario(document)),
                         ["road.edges[0].lanes[0].buffer_width_m"])
        # A buffered lane needs a buffer; a painted lane does not use one.
        bike["buffer_width_m"] = None
        self.assertEqual(paths(scenario.validate_scenario(document)),
                         ["road.edges[0].lanes[0].buffer_width_m"])
        bike.update(facility="painted", buffer_width_m=0.6)
        self.assertEqual(paths(scenario.validate_scenario(document)),
                         ["road.edges[0].lanes[0].buffer_width_m"])
        # Only a bicycle lane carries a facility at all.
        bike.update(use="general", facility="separated", buffer_width_m=None)
        self.assertEqual(paths(scenario.validate_scenario(document)),
                         ["road.edges[0].lanes[0].facility"])
        bike["facility"] = "sharrows"
        bike["use"] = "bicycle"
        self.assertEqual(paths(scenario.validate_scenario(document)),
                         ["road.edges[0].lanes[0].facility"])

    def test_cross_section_fields_follow_the_model(self):
        document = sample()
        document["road"]["cross_section"] = {
            "median": {"type": "raised", "width_m": 1.5},
            "sidewalk": {"left_present": True, "left_width_m": 1.5, "right_present": False},
            "curb": {"present": True, "height_m": 0.15},
        }
        self.assertEqual(scenario.validate_scenario(document), [])
        document["road"]["cross_section"] = {
            "median": {"type": "trees", "width_m": 99.0},
            "sidewalk": {"left_present": False, "left_width_m": 1.5, "right_present": True},
            "curb": {"present": False, "height_m": 0.15},
        }
        self.assertEqual(paths(scenario.validate_scenario(document)), [
            "road.cross_section.median.type",
            "road.cross_section.median.width_m",
            "road.cross_section.sidewalk.left_width_m",
            "road.cross_section.curb.height_m",
        ])


class LaneUseTest(unittest.TestCase):
    def test_bus_and_bicycle_lanes_compile_to_allow(self):
        document = sample()
        lanes = document["road"]["edges"][0]["lanes"]
        lanes[0]["use"] = "bicycle"
        lanes[1]["use"] = "bus"
        xml = scenario.edges_xml(document)
        self.assertIn('<lane index="0" width="3.5" allow="bicycle"/>', xml)
        self.assertIn('<lane index="1" width="3.5" allow="bus"/>', xml)
        self.assertNotIn("allow", xml.split("</edge>")[1])

    def test_a_buffered_bike_lane_carries_its_buffer_in_the_width(self):
        document = sample()
        bike = document["road"]["edges"][0]["lanes"][0]
        bike.update(use="bicycle", width_m=1.8, facility="buffered", buffer_width_m=0.6)
        xml = scenario.edges_xml(document)
        self.assertIn('<lane index="0" width="2.4" allow="bicycle"/>', xml)
        # A separated bike lane takes its buffer the same way; painted keeps its width.
        bike["facility"] = "separated"
        self.assertIn('<lane index="0" width="2.4" allow="bicycle"/>', scenario.edges_xml(document))
        bike.update(facility="painted", buffer_width_m=None)
        self.assertIn('<lane index="0" width="1.8" allow="bicycle"/>', scenario.edges_xml(document))


class FlowOrderTest(unittest.TestCase):
    def test_flows_are_written_by_departure_so_sumo_keeps_them_all(self):
        xml = scenario.routes_xml(sample())
        ids = [line.split('id="')[1].split('"')[0] for line in xml.splitlines() if "<flow " in line]
        # The sample authors eb-truck (10 s) before eb-bus (5 s); sumo would drop the bus.
        self.assertEqual(ids, ["eb", "wb", "nb", "sb", "eb-bus", "eb-truck"])


class FakeSession:
    """Stands in for session.Session: records lifecycle calls, never starts sumo."""

    instances = []

    def __init__(self, net_file, route_file, sumo_bin, begin, end, step, seed,
                 on_snapshot=None, on_status=None, speed=1.0, host=None, scenario_hash=None):
        self.net_file = net_file
        self.seed = seed
        self.scenario_hash = scenario_hash
        self.on_snapshot = on_snapshot
        self.calls = []
        FakeSession.instances.append(self)

    def start(self, port):
        self.calls.append("start")

    def play(self):
        self.calls.append("play")

    def stop(self):
        self.calls.append("stop")

    def status(self):
        return {"type": "status", "state": "loading", "seed": self.seed,
                "scenarioHash": self.scenario_hash}


def fake_compile(document, netconvert_bin, out_dir):
    os.makedirs(out_dir, exist_ok=True)
    net = os.path.join(out_dir, "net.net.xml")
    with open(net, "w", encoding="utf-8") as handle:
        handle.write("<net revision=\"%d\"/>" % document["revision"])
    return {"net": net, "routes": os.path.join(out_dir, "routes.rou.xml")}


class RecordingSocket:
    def __init__(self):
        self.messages = []

    def write_message(self, text):
        self.messages.append(json.loads(text))


class RunEndpointTest(tornado.testing.AsyncHTTPTestCase):
    def setUp(self):
        FakeSession.instances = []
        self.directory = tempfile.mkdtemp(prefix="run-http-test-")
        net = os.path.join(self.directory, "initial.net.xml")
        with open(net, "w", encoding="utf-8") as handle:
            handle.write("<net/>")
        self.patches = [mock.patch.object(server, "Session", FakeSession),
                        mock.patch.object(server, "compile_scenario", fake_compile)]
        for patch in self.patches:
            patch.start()
        self.initial_net = net
        super().setUp()

    def tearDown(self):
        super().tearDown()
        for patch in self.patches:
            patch.stop()

    def get_app(self):
        self.bridge = server.Bridge(
            self.io_loop, self.initial_net, "routes.rou.xml", "sumo", 0, 600, 1, 42, 1.0,
            scenario=sample(), scenario_hash=scenario.scenario_hash(sample()),
            netconvert_bin="netconvert", out_root=self.directory)
        self.socket = RecordingSocket()
        self.bridge.sockets.add(self.socket)
        handlers = {"bridge": self.bridge}
        return tornado.web.Application([(r"/run", server.RunHandler, handlers),
                                        (r"/scenario", server.ScenarioHandler, handlers)])

    def post_run(self, body):
        return self.fetch("/run", method="POST",
                          body=body if isinstance(body, str) else json.dumps(body))

    def edited(self):
        document = copy.deepcopy(sample())
        document["revision"] = 2
        for edge in document["road"]["edges"]:
            for lane in edge["lanes"]:
                lane["width_m"] = 3.2
        return document

    def test_get_scenario_returns_the_active_document_and_hash(self):
        response = self.fetch("/scenario")
        self.assertEqual(response.code, 200)
        body = json.loads(response.body)
        self.assertEqual(body["scenario"]["id"], "ma-intersection")
        self.assertEqual(body["scenarioHash"], scenario.scenario_hash(sample()))
        self.assertEqual(response.headers["Access-Control-Allow-Origin"], "*")

    def test_get_scenario_without_one_is_409(self):
        self.bridge.scenario = None
        response = self.fetch("/scenario")
        self.assertEqual(response.code, 409)
        self.assertEqual(json.loads(response.body)["error"]["code"], "no_active_scenario")

    def test_run_rebuilds_restarts_and_announces_the_new_scene(self):
        old = self.bridge.session
        response = self.post_run({"scenario": self.edited()})
        self.assertEqual(response.code, 200)
        body = json.loads(response.body)
        digest = scenario.scenario_hash(self.edited())
        self.assertEqual(body["scenarioHash"], digest)
        self.assertEqual(body["revision"], 2)
        self.assertEqual(old.calls, ["stop"])
        new = self.bridge.session
        self.assertIsNot(new, old)
        self.assertEqual(new.calls, ["start", "play"])
        self.assertEqual(new.scenario_hash, digest)
        self.assertEqual(self.bridge.scenario["revision"], 2)
        # Versioned output directory per revision + content.
        self.assertIn(os.path.join("rev-2-" + digest[:12], "net.net.xml"), new.net_file)
        kinds = [message["type"] for message in self.socket.messages]
        self.assertEqual(kinds, ["scene", "status"])
        self.assertIn('revision="2"', self.socket.messages[0]["netXml"])

    def test_output_of_a_replaced_session_is_dropped(self):
        old = self.bridge.session
        self.post_run({"scenario": self.edited()})
        self.socket.messages = []
        old.on_snapshot({"simTimeMs": 1})
        self.bridge.session.on_snapshot({"simTimeMs": 2})
        self.io_loop.run_sync(lambda: None)
        self.assertEqual(self.socket.messages, [{"simTimeMs": 2}])

    def test_invalid_scenario_is_400_with_paths_and_the_old_run_keeps_going(self):
        document = self.edited()
        document["road"]["edges"][0]["lanes"][0]["width_m"] = -1
        old = self.bridge.session
        response = self.post_run({"scenario": document})
        self.assertEqual(response.code, 400)
        error = json.loads(response.body)["error"]
        self.assertEqual(error["code"], "invalid_scenario")
        self.assertEqual(error["issues"][0]["path"], "road.edges[0].lanes[0].width_m")
        self.assertIs(self.bridge.session, old)
        self.assertEqual(old.calls, [])

    def test_compile_failure_is_422_and_the_old_run_keeps_going(self):
        old = self.bridge.session

        def failing(*_args):
            raise scenario.CompileError("netconvert failed (exit 1): bad edge")

        with mock.patch.object(server, "compile_scenario", failing):
            response = self.post_run({"scenario": self.edited()})
        self.assertEqual(response.code, 422)
        self.assertIn("bad edge", json.loads(response.body)["error"]["message"])
        self.assertIs(self.bridge.session, old)

    def test_no_netconvert_is_503(self):
        self.bridge.netconvert_bin = None
        response = self.post_run({"scenario": self.edited()})
        self.assertEqual(response.code, 503)
        self.assertEqual(json.loads(response.body)["error"]["code"], "compile_unavailable")

    def test_bad_json_and_concurrent_rebuild_are_refused(self):
        self.assertEqual(self.post_run("{nope").code, 400)
        self.bridge.rebuilding = True
        response = self.post_run({"scenario": self.edited()})
        self.assertEqual(response.code, 409)
        self.assertEqual(json.loads(response.body)["error"]["code"], "run_in_progress")


if __name__ == "__main__":
    unittest.main()
