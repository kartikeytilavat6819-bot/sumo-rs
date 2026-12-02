"""HTTP tests for the engine routes (engine_routes.py) mounted next to the bridge routes.

Run from the repository root:
    python -m unittest discover -s tools/sumo_bridge/tests

No engine binary is needed: the routes are given a small Python stand-in that
speaks the same contract (``<bin> <kind> -``, request JSON on stdin, reply JSON
on stdout, non-zero exit with the error on stderr). The replies are therefore
the stand-in's, so these tests check the HTTP layer, not engine numerics.
"""
import json
import os
import sys
import unittest
from unittest import mock

import tornado.testing
import tornado.web

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))

import server  # noqa: E402
import engine_routes  # noqa: E402

FAKE_ENGINE = r'''
import json, sys
kind, request = sys.argv[1], json.load(sys.stdin)
if kind == "vap":
    if not request.get("vap_source", "").startswith("PROGRAM "):
        sys.stderr.write("unknown program\n")
        sys.exit(2)
    cycle = ["Red", "Green", "Amber"]
    reply = {"program": request["vap_source"].split()[1],
             "steps": [{"time": i + 1.0, "displays": {"1": cycle[i % 3]}, "vars": {}}
                       for i in range(len(request["steps"]))]}
elif kind == "rbc":
    phases, time, reply = request["phases"], 0, []
    for i, step in enumerate(request["steps"]):
        time += step["dt"]
        active = phases[i % len(phases)]["sg_id"]
        reply.append({"time": time, "outputs": [
            {"sg_id": p["sg_id"], "color": 3 if p["sg_id"] == active else 1}
            for p in phases]})
else:
    steps, dt = request["request"]["steps"], request["request"]["config"]["dt"]
    reply = {"agents": [
        {"id": a["id"], "pos": [a["pos"][0] + a["vel"][0] * dt * steps,
                                a["pos"][1] + a["vel"][1] * dt * steps],
         "vel": a["vel"], "cell": [0, 0]} for a in request["population"]["agents"]]}
json.dump(reply, sys.stdout)
'''

FAKE_BINARY = [sys.executable, "-c", FAKE_ENGINE]


class EngineRoutesTest(tornado.testing.AsyncHTTPTestCase):
    def get_app(self):
        bridge = mock.Mock()
        bridge.scenario = {"schema_version": 1, "name": "fixture"}
        bridge.session.scenario_hash = "abc123"
        bridge.session.status.return_value = {"type": "status", "state": "running"}
        # Same mounting as server.main: bridge routes + engine_routes.routes(binary).
        return tornado.web.Application([
            (r"/scenario", server.ScenarioHandler, {"bridge": bridge}),
            (r"/health", server.HealthHandler, {"bridge": bridge}),
        ] + engine_routes.routes(FAKE_BINARY))

    def post(self, path, body):
        if not isinstance(body, (str, bytes)):
            body = json.dumps(body)
        return self.fetch(path, method="POST", body=body,
                          headers={"Content-Type": "application/json"})

    def test_vap_returns_signal_group_sequence(self):
        response = self.post("/vap", {"vap_source": "PROGRAM demo; ", "pua_source": "",
                                      "config": {}, "steps": [{}, {}, {}, {}]})
        self.assertEqual(response.code, 200)
        body = json.loads(response.body)
        self.assertEqual(body["program"], "demo;")
        self.assertEqual([step["displays"]["1"] for step in body["steps"]],
                         ["Red", "Green", "Amber", "Red"])
        self.assertEqual(response.headers["Access-Control-Allow-Origin"], "*")

    def test_rbc_returns_transitions(self):
        response = self.post("/rbc", {"phases": [{"sg_id": 1}, {"sg_id": 2}],
                                      "steps": [{"dt": 100, "actuated": []}] * 3})
        self.assertEqual(response.code, 200)
        body = json.loads(response.body)
        self.assertEqual([step["time"] for step in body], [100, 200, 300])
        greens = [[o["sg_id"] for o in step["outputs"] if o["color"] == 3] for step in body]
        self.assertEqual(greens, [[1], [2], [1]])

    def test_pedestrians_returns_a_frame(self):
        response = self.post("/pedestrians", {
            "population": {"agents": [{"id": 7, "pos": [0.0, 0.0], "vel": [1.0, 0.5]}]},
            "motion": [{}],
            "request": {"params": [], "walls": [], "config": {"dt": 0.5}, "steps": 2}})
        self.assertEqual(response.code, 200)
        agents = json.loads(response.body)["agents"]
        self.assertEqual(len(agents), 1)
        self.assertEqual(set(agents[0]), {"id", "pos", "vel", "cell"})
        self.assertEqual(agents[0]["id"], 7)
        self.assertEqual(agents[0]["pos"], [1.0, 0.5])

    def test_malformed_json_is_400_bad_json(self):
        response = self.post("/vap", "{not json")
        self.assertEqual(response.code, 400)
        self.assertEqual(json.loads(response.body),
                         {"error": {"code": "bad_json", "message": "request body is not JSON"}})

    def test_non_object_body_is_400_bad_request(self):
        response = self.post("/rbc", [1, 2])
        self.assertEqual(response.code, 400)
        self.assertEqual(json.loads(response.body)["error"]["code"], "bad_request")

    def test_unknown_program_is_422_engine_rejected(self):
        response = self.post("/vap", {"vap_source": "garbage", "pua_source": "",
                                      "config": {}, "steps": []})
        self.assertEqual(response.code, 422)
        self.assertEqual(json.loads(response.body),
                         {"error": {"code": "engine_rejected", "message": "unknown program"}})

    def test_health_and_scenario_still_work(self):
        health = self.fetch("/health")
        self.assertEqual(health.code, 200)
        self.assertEqual(json.loads(health.body)["state"], "running")
        scenario = self.fetch("/scenario")
        self.assertEqual(scenario.code, 200)
        self.assertEqual(json.loads(scenario.body),
                         {"scenario": {"schema_version": 1, "name": "fixture"},
                          "scenarioHash": "abc123"})


class NoEngineTest(tornado.testing.AsyncHTTPTestCase):
    def get_app(self):
        with mock.patch.dict(os.environ, {"VISSIM_ENGINE_BIN": ""}):
            return tornado.web.Application(engine_routes.routes())

    def test_missing_binary_is_503_engine_unavailable(self):
        response = self.fetch("/pedestrians", method="POST", body="{}")
        self.assertEqual(response.code, 503)
        self.assertEqual(json.loads(response.body)["error"]["code"], "engine_unavailable")


if __name__ == "__main__":
    unittest.main()
