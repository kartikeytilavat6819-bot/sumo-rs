"""Tornado sidecar that exposes one SUMO run to the browser.

Endpoints
  /ws         WebSocket: Snapshot v1 messages plus validated commands
  /standards  GET: standards report for the active scenario
              POST {"scenario": {...}} or a bare scenario: evaluate that one
  /scenario   GET: the active scenario document
  /run        POST {"scenario": {...}}: validate, compile and start a new run
  /health     JSON status, for readiness probes
  /vap /rbc /pedestrians  POST: VISSIM-port engine requests (engine_routes.py)
  /           plain-text pointer to the README

Run: python tools/sumo_bridge/server.py --scenario <scenario.json> \\
         --sumo <sumo binary> --netconvert <netconvert binary> \\
         --standards-bin <standards-eval binary> --engine-bin <engine binary>
"""
import argparse
import json
import os
import socket
import sys
import tempfile

import tornado.ioloop
import tornado.web
import tornado.websocket

import standards
import osm
import engine_bin
from scenario import (CompileError, compile_scenario, load_scenario, scenario_hash,
                      validate_scenario)
from session import CommandError, SNAPSHOT_SCHEMA_VERSION, Session


class RunError(Exception):
    """A rejected run request; `issues` carries P10 `path`/`message` pairs."""

    def __init__(self, code, message, issues=None):
        super().__init__(message)
        self.code = code
        self.message = message
        self.issues = issues or []


class Bridge:
    """The session plus its connected browsers."""

    def __init__(self, loop, net_file, route_file, sumo_bin, begin, end, step, seed, speed,
                 scenario=None, standards_bin=None, scenario_hash=None, netconvert_bin=None,
                 out_root=None):
        self.loop = loop
        self.sockets = set()
        self.scenario = scenario
        self.standards_bin = standards_bin
        self.sumo_bin = sumo_bin
        self.speed = speed
        self.netconvert_bin = netconvert_bin
        self.out_root = out_root
        self.net_file = net_file
        self.generation = 0
        self.rebuilding = False
        self.session = self._new_session(net_file, route_file, begin, end, step, seed,
                                         scenario_hash)

    def _new_session(self, net_file, route_file, begin, end, step, seed, digest):
        generation = self.generation
        return Session(net_file, route_file, self.sumo_bin, begin, end, step, seed,
                       on_snapshot=lambda payload: self.emit(generation, payload),
                       on_status=lambda payload: self.emit(generation, payload),
                       speed=self.speed, host="127.0.0.1", scenario_hash=digest)

    # Called from the session thread; hop onto the IOLoop before touching sockets.
    # A replaced session may still publish while it shuts down: drop its output.
    def emit(self, generation, payload):
        self.loop.add_callback(self._broadcast_if_current, generation, payload)

    def _broadcast_if_current(self, generation, payload):
        if generation == self.generation:
            self.broadcast(payload)

    def scene_message(self):
        with open(self.net_file, "r", encoding="utf-8") as handle:
            return {"type": "scene", "schemaVersion": 1, "netXml": handle.read()}

    def compile_run(self, document):
        """Validate and compile a run request. Thread-safe: touches no session state."""
        issues = validate_scenario(document)
        if issues:
            raise RunError("invalid_scenario", "the scenario has %d problem(s)" % len(issues),
                           issues)
        if not self.netconvert_bin:
            raise RunError("compile_unavailable",
                           "the bridge has no netconvert binary (--netconvert)")
        digest = scenario_hash(document)
        if self.out_root is None:
            self.out_root = tempfile.mkdtemp(prefix="sumo-bridge-runs-")
        # Versioned: one directory per (revision, content), so runs never overwrite each other.
        out_dir = os.path.join(self.out_root,"rev-%d-%s" % (document["revision"], digest[:12]))
        try:
            files = compile_scenario(document, self.netconvert_bin, out_dir)
        except (CompileError, OSError) as error:
            raise RunError("compile_failed", str(error))
        return files, digest

    def swap_session(self, document, files, digest):
        """On the IOLoop: make the compiled run current and tell every browser.

        Returns the replaced session; the caller stops it off the loop thread.
        """
        simulation = document["simulation"]
        old = self.session
        self.generation += 1
        self.session = self._new_session(
            files["net"], files["routes"], simulation["begin_s"], simulation["end_s"],
            simulation["step_s"], simulation["random_seed"], digest)
        self.scenario = document
        self.net_file = files["net"]
        self.broadcast(self.scene_message())
        self.broadcast(self.session.status())
        return old

    def start_current(self):
        self.session.start(free_port())
        # A requested run streams at once: the browser asked for it.
        self.session.play()

    def broadcast(self, payload):
        for socket_handler in list(self.sockets):
            try:
                socket_handler.write_message(json.dumps(payload))
            except tornado.websocket.WebSocketClosedError:
                self.sockets.discard(socket_handler)

    def evaluate_standards(self, scenario_document=None):
        """Report for `scenario_document`, or for the scenario this run used."""
        document = self.scenario if scenario_document is None else scenario_document
        if document is None:
            raise standards.StandardsError(
                "no_active_scenario",
                "the bridge was started without --scenario, so there is no "
                "active scenario; POST a scenario document to /standards")
        return standards.evaluate(document, self.standards_bin)

    def command(self, message):
        """Validate one browser message and return the reply payload."""
        if not isinstance(message, dict):
            raise CommandError("bad_command", "message must be a JSON object")
        kind = message.get("type")
        if kind == "hello":
            return self._hello(message)
        if kind == "play":
            self.session.play()
            return {"type": "ack", "command": "play"}
        if kind == "pause":
            self.session.pause()
            return {"type": "ack", "command": "pause"}
        if kind == "step":
            steps = message.get("steps", 1)
            self.session.step(steps)
            return {"type": "ack", "command": "step", "steps": steps}
        if kind == "signal":
            self.session.set_signal(message.get("signalId"), message.get("state"))
            return {"type": "ack", "command": "signal", "signalId": message.get("signalId")}
        raise CommandError("bad_command", "unknown command type %r" % (kind,))

    def _hello(self, message):
        version = message.get("schemaVersion")
        if not isinstance(version, int) or isinstance(version, bool) or version < 1:
            raise CommandError(
                "unsupported_schema_version", "hello needs an integer schemaVersion >= 1")
        if version > SNAPSHOT_SCHEMA_VERSION:
            raise CommandError(
                "unsupported_schema_version",
                "client schemaVersion %d is newer than the bridge's %d"
                % (version, SNAPSHOT_SCHEMA_VERSION))
        return {"type": "ack", "command": "hello", "schemaVersion": SNAPSHOT_SCHEMA_VERSION}


class SnapshotSocket(tornado.websocket.WebSocketHandler):
    def initialize(self, bridge):
        self.bridge = bridge

    def check_origin(self, origin):
        # Local tool: a file:// page or the Vite dev server both need to connect.
        return True

    def open(self):
        self.bridge.sockets.add(self)
        try:
            self.write_message(json.dumps(self.bridge.scene_message()))
            self.write_message(json.dumps(self.bridge.session.status()))
            snapshot = self.bridge.session.snapshot()
            if snapshot is not None:
                self.write_message(json.dumps(snapshot))
        except tornado.websocket.WebSocketClosedError:
            self.bridge.sockets.discard(self)

    def on_close(self):
        self.bridge.sockets.discard(self)

    def on_message(self, raw):
        try:
            message = json.loads(raw)
        except ValueError:
            self.write_message(json.dumps(
                {"type": "error", "code": "bad_json", "message": "message is not JSON"}))
            return
        try:
            reply = self.bridge.command(message)
        except CommandError as error:
            reply = {"type": "error", "code": error.code, "message": error.message}
        self.write_message(json.dumps(reply))
        if reply.get("code") == "unsupported_schema_version":
            self.close(1002, "unsupported schema version")


class HealthHandler(tornado.web.RequestHandler):
    def initialize(self, bridge):
        self.bridge = bridge

    def get(self):
        self.set_header("Content-Type", "application/json")
        self.write(json.dumps(self.bridge.session.status()))


class JsonHandler(tornado.web.RequestHandler):
    """JSON replies with CORS for the Vite dev server or a file:// page."""

    def initialize(self, bridge):
        self.bridge = bridge

    def set_cors_headers(self):
        # The browser may be a Vite dev server on another loopback port, or a
        # file:// page; the bridge binds to loopback and holds no secrets.
        self.set_header("Access-Control-Allow-Origin", "*")

    def options(self, *args):
        self.set_status(204)
        self.set_cors_headers()
        self.set_header("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
        self.set_header("Access-Control-Allow-Headers", "Content-Type")
        self.finish()

    def reply(self, status, payload):
        self.set_status(status)
        self.set_cors_headers()
        self.set_header("Content-Type", "application/json")
        self.write(json.dumps(payload))

    def fail(self, status, code, message, issues=None):
        error = {"code": code, "message": message}
        if issues:
            error["issues"] = issues
        self.reply(status, {"error": error})

    def json_body(self):
        """(ok, document): {"scenario": {...}} or a bare document; ok is False after a 400."""
        try:
            body = json.loads(self.request.body or b"{}")
        except ValueError:
            self.fail(400, "bad_json", "request body is not JSON")
            return False, None
        if isinstance(body, dict) and "scenario" in body:
            return True, body.get("scenario")
        return True, body


class ScenarioHandler(JsonHandler):
    """The scenario document of the current run, so the browser can edit it."""

    def get(self):
        if self.bridge.scenario is None:
            self.fail(409, "no_active_scenario",
                      "the bridge was started without --scenario; load a scenario file")
            return
        self.reply(200, {"scenario": self.bridge.scenario,
                         "scenarioHash": self.bridge.session.scenario_hash})


class RunHandler(JsonHandler):
    """Validate, compile and start a new run. The old run keeps going until the new one compiled."""

    STATUS = {"invalid_scenario": 400, "run_in_progress": 409, "compile_failed": 422,
              "compile_unavailable": 503}

    async def post(self):
        ok, document = self.json_body()
        if not ok:
            return
        bridge = self.bridge
        if bridge.rebuilding:
            self.fail(409, "run_in_progress", "a rebuild is already running; wait for it")
            return
        bridge.rebuilding = True
        loop = tornado.ioloop.IOLoop.current()
        try:
            files, digest = await loop.run_in_executor(None, bridge.compile_run, document)
            old = bridge.swap_session(document, files, digest)
            await loop.run_in_executor(None, old.stop)
            await loop.run_in_executor(None, bridge.start_current)
        except RunError as error:
            self.fail(self.STATUS.get(error.code, 500), error.code, error.message, error.issues)
            return
        except Exception as error:  # report it; never leave the request hanging
            self.fail(500, "run_failed", "%s: %s" % (type(error).__name__, error))
            return
        finally:
            bridge.rebuilding = False
        self.reply(200, {"scenarioHash": digest, "revision": document["revision"],
                         "status": bridge.session.status()})


class StandardsHandler(JsonHandler):
    """Source-linked standards results for the active or a supplied scenario."""

    #: Status per evaluation failure code.
    STATUS = {
        "bad_json": 400,
        "invalid_scenario": 400,
        "unsupported_schema_version": 400,
        "no_active_scenario": 409,
        "standards_unavailable": 503,
        "standards_timeout": 504,
    }

    def get(self):
        self.evaluate(None)

    def post(self):
        ok, document = self.json_body()
        if ok:
            self.evaluate(document)

    def evaluate(self, document):
        try:
            report = self.bridge.evaluate_standards(document)
        except standards.StandardsError as error:
            self.fail(self.STATUS.get(error.code, 500), error.code, error.message)
            return
        self.reply(200, report)


#: Status per OpenStreetMap location failure code.
OSM_STATUS = {
    "bad_query": 400,
    "geocoder_unavailable": 503,
    "osm_unavailable": 503,
    "bad_osm": 502,
    "unknown_survey": 404,
    "unknown_junction": 404,
    "too_few_approaches": 422,
    "unusable_junction": 422,
}


class LocationSearchHandler(JsonHandler):
    """Place suggestions for the location panel (Nominatim, proxied for its User-Agent)."""
    async def post(self):
        ok, body = self.json_body()
        if not ok:
            return
        query = body.get("query") if isinstance(body, dict) else None
        if not isinstance(query, str):
            self.fail(400, "bad_query", "query must be a string")
            return
        loop = tornado.ioloop.IOLoop.current()
        try:
            results = await loop.run_in_executor(None, osm.search_places, query)
        except osm.OsmError as error:
            self.fail(OSM_STATUS.get(error.code, 503), error.code, error.message)
            return
        self.reply(200, {"results": results})


class LocationSurveyHandler(JsonHandler):
    """Fetch the OSM extract around a point and list its junctions with 3+ approaches."""

    async def post(self):
        ok, body = self.json_body()
        if not ok:
            return
        try:
            lat, lon, radius = location_request(body)
        except ValueError as error:
            self.fail(400, "bad_coordinates", str(error))
            return
        loop = tornado.ioloop.IOLoop.current()
        try:
            text = await loop.run_in_executor(None, osm.fetch_extract, lat, lon, radius)
            survey_id, junctions, fetched_at = await loop.run_in_executor(
                None, osm.store_survey, text, lat, lon, radius)
        except osm.OsmError as error:
            self.fail(OSM_STATUS.get(error.code, 503), error.code, error.message)
            return
        self.reply(200, {
            "surveyId": survey_id,
            "junctions": junctions,
            "source": dict(osm.ATTRIBUTION, fetchedAt=fetched_at),
        })


class LocationScenarioHandler(JsonHandler):
    """Build the study scenario for one junction of a stored survey."""

    async def post(self):
        ok, body = self.json_body()
        if not ok:
            return
        if not isinstance(body, dict):
            self.fail(400, "bad_request", "body must be an object")
            return
        survey_id, junction_id = body.get("surveyId"), body.get("junctionId")
        if not isinstance(survey_id, str) or not isinstance(junction_id, str):
            self.fail(400, "bad_request", "surveyId and junctionId must be strings")
            return
        label = body.get("label") if isinstance(body.get("label"), str) else ""
        loop = tornado.ioloop.IOLoop.current()
        try:
            document, source = await loop.run_in_executor(
                None, osm.scenario_for, survey_id, junction_id, label)
        except osm.OsmError as error:
            self.fail(OSM_STATUS.get(error.code, 503), error.code, error.message)
            return
        self.reply(200, {"scenario": document, "source": source})


class IndexHandler(tornado.web.RequestHandler):
    def get(self):
        self.set_header("Content-Type", "text/plain; charset=utf-8")
        self.write("sumo bridge: /ws for snapshots, /health for status, "
                   "/standards for source-linked standards results, "
                   "GET /scenario and POST /run to edit and rerun; "
                   "/location/search, /location/survey and /location/scenario "
                   "build a study area from OpenStreetMap.\n")


def location_request(body):
    """Validated (lat, lon, radius_m) for /location/survey."""
    if not isinstance(body, dict):
        raise ValueError("body must be an object")
    try:
        lat = float(body["lat"])
        lon = float(body["lon"])
    except (KeyError, TypeError, ValueError):
        raise ValueError("lat and lon must be numbers")
    if not -90.0 <= lat <= 90.0 or not -180.0 <= lon <= 180.0:
        raise ValueError("lat must be within [-90, 90] and lon within [-180, 180]")
    try:
        radius = float(body.get("radius_m", 400))
    except (TypeError, ValueError):
        raise ValueError("radius_m must be a number")
    return lat, lon, max(100.0, min(radius, 800.0))



def free_port():
    """A free localhost port for sumo's TraCI listener."""
    probe = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    try:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]
    finally:
        probe.close()


def parse_args(argv):
    parser = argparse.ArgumentParser(description="SUMO Lab bridge sidecar")
    parser.add_argument("--scenario", help="P10 scenario JSON to compile with netconvert")
    parser.add_argument("--net-file", help="prebuilt .net.xml (skips netconvert)")
    parser.add_argument("--route-file", help="routes .rou.xml for --net-file")
    parser.add_argument("--sumo", default=os.environ.get("SUMO_BIN"),
                        help="sumo binary (default: $SUMO_BIN)")
    parser.add_argument("--netconvert", default=os.environ.get("NETCONVERT_BIN"),
                        help="netconvert binary (default: $NETCONVERT_BIN)")
    parser.add_argument("--standards-bin", default=standards.find_binary(),
                        help="standards-eval binary for /standards "
                             "(default: $STANDARDS_EVAL_BIN)")
    parser.add_argument("--engine-bin", default=engine_bin.find(),
                        help="engine binary for /vap, /rbc and /pedestrians "
                             "(default: $VISSIM_ENGINE_BIN, else searched; see engine_bin.py)")
    parser.add_argument("--out-dir", help="where compiled files go (default: a temp dir)")
    parser.add_argument("--port", type=int, default=8765, help="HTTP/WebSocket port")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--begin", type=float, default=0.0)
    parser.add_argument("--end", type=float, default=600.0)
    parser.add_argument("--step", type=float, default=1.0)
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument("--speed", type=float, default=8.0,
                        help="simulated seconds per wall-clock second while playing; "
                             "8 finishes the 10-minute sample run in about 75 s")
    return parser.parse_args(argv)


def run_config(args, scenario_document=None):
    """Return (net_file, route_file, begin, end, step, seed, scenario_hash)."""
    if args.scenario is None:
        if not args.net_file or not args.route_file:
            raise SystemExit("pass --scenario, or both --net-file and --route-file")
        return args.net_file, args.route_file, args.begin, args.end, args.step, args.seed, None
    scenario_document = scenario_document or load_scenario(args.scenario)
    simulation = scenario_document["simulation"]
    net_file, route_file = args.net_file, args.route_file
    if not net_file or not route_file:
        if not args.netconvert:
            raise SystemExit("compiling a scenario needs --netconvert (or $NETCONVERT_BIN)")
        out_dir = args.out_dir or tempfile.mkdtemp(prefix="sumo-bridge-")
        files = compile_scenario(scenario_document, args.netconvert, out_dir)
        net_file, route_file = files["net"], files["routes"]
    return (net_file, route_file, simulation["begin_s"], simulation["end_s"],
            simulation["step_s"], simulation["random_seed"],
            scenario_hash(scenario_document))


def main(argv=None):
    args = parse_args(argv)
    if not args.sumo:
        raise SystemExit("pass --sumo (or set SUMO_BIN)")
    try:
        scenario_document = load_scenario(args.scenario) if args.scenario else None
        net_file, route_file, begin, end, step, seed, scenario_digest = run_config(
            args, scenario_document)
    except CompileError as error:
        raise SystemExit("scenario compile failed: %s" % error)

    loop = tornado.ioloop.IOLoop.current()
    bridge = Bridge(loop, net_file, route_file, args.sumo, begin, end, step, seed, args.speed,
                    scenario=scenario_document, standards_bin=args.standards_bin,
                    scenario_hash=scenario_digest, netconvert_bin=args.netconvert,
                    out_root=args.out_dir or tempfile.mkdtemp(prefix="sumo-bridge-runs-"))

    import engine_routes  # here, not at the top: engine_routes imports JsonHandler from server

    app = tornado.web.Application(
        [
            (r"/ws", SnapshotSocket, {"bridge": bridge}),
            (r"/standards", StandardsHandler, {"bridge": bridge}),
            (r"/scenario", ScenarioHandler, {"bridge": bridge}),
            (r"/location/search", LocationSearchHandler, {"bridge": bridge}),
            (r"/location/survey", LocationSurveyHandler, {"bridge": bridge}),
            (r"/location/scenario", LocationScenarioHandler, {"bridge": bridge}),
            (r"/run", RunHandler, {"bridge": bridge}),
            (r"/health", HealthHandler, {"bridge": bridge}),
            (r"/", IndexHandler),
        ] + engine_routes.routes(args.engine_bin),
    )
    app.listen(args.port, address=args.host)
    bridge.session.start(free_port())
    print("sumo bridge on http://%s:%d  (ws://%s:%d/ws)"
          % (args.host, args.port, args.host, args.port))
    try:
        loop.start()
    except KeyboardInterrupt:
        pass
    finally:
        bridge.session.stop()


if __name__ == "__main__":
    sys.exit(main())
