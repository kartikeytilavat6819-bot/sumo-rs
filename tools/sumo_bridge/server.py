"""Tornado sidecar that exposes one SUMO run to the browser.

Endpoints
  /ws      WebSocket: Snapshot v1 messages plus validated commands
  /health   JSON status, for readiness probes
  /        plain-text pointer to the README

Run: python tools/sumo_bridge/server.py --scenario <scenario.json> \\
         --sumo <sumo binary> --netconvert <netconvert binary>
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

from scenario import CompileError, compile_scenario, load_scenario, scenario_hash
from session import CommandError, SNAPSHOT_SCHEMA_VERSION, Session


class Bridge:
    """The session plus its connected browsers."""

    def __init__(self, loop, net_file, route_file, sumo_bin, begin, end, step, seed, speed,
                 scenario_hash=None):
        self.loop = loop
        self.sockets = set()
        self.session = Session(net_file, route_file, sumo_bin, begin, end, step, seed,
                               on_snapshot=self.on_snapshot, on_status=self.on_status,
                               speed=speed, host="127.0.0.1", scenario_hash=scenario_hash)

    # Called from the session thread; hop onto the IOLoop before touching sockets.
    def on_snapshot(self, snapshot):
        self.loop.add_callback(self.broadcast, snapshot)

    def on_status(self, status):
        self.loop.add_callback(self.broadcast, status)

    def broadcast(self, payload):
        for socket_handler in list(self.sockets):
            try:
                socket_handler.write_message(json.dumps(payload))
            except tornado.websocket.WebSocketClosedError:
                self.sockets.discard(socket_handler)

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
        self.write_message(json.dumps(self.bridge.session.status()))
        snapshot = self.bridge.session.snapshot()
        if snapshot is not None:
            self.write_message(json.dumps(snapshot))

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


class IndexHandler(tornado.web.RequestHandler):
    def get(self):
        self.set_header("Content-Type", "text/plain; charset=utf-8")
        self.write("sumo bridge: connect to /ws for snapshots, /health for status.\n")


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
    parser.add_argument("--out-dir", help="where compiled files go (default: a temp dir)")
    parser.add_argument("--port", type=int, default=8765, help="HTTP/WebSocket port")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--begin", type=float, default=0.0)
    parser.add_argument("--end", type=float, default=600.0)
    parser.add_argument("--step", type=float, default=1.0)
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument("--speed", type=float, default=1.0,
                        help="simulated seconds per wall-clock second while playing")
    return parser.parse_args(argv)


def run_config(args):
    """Return (net_file, route_file, begin, end, step, seed, scenario_hash)."""
    if args.scenario is None:
        if not args.net_file or not args.route_file:
            raise SystemExit("pass --scenario, or both --net-file and --route-file")
        return args.net_file, args.route_file, args.begin, args.end, args.step, args.seed, None
    scenario_document = load_scenario(args.scenario)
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
        net_file, route_file, begin, end, step, seed, scenario_digest = run_config(args)
    except CompileError as error:
        raise SystemExit("scenario compile failed: %s" % error)

    loop = tornado.ioloop.IOLoop.current()
    bridge = Bridge(loop, net_file, route_file, args.sumo, begin, end, step, seed, args.speed,
                    scenario_hash=scenario_digest)

    app = tornado.web.Application(
        [
            (r"/ws", SnapshotSocket, {"bridge": bridge}),
            (r"/health", HealthHandler, {"bridge": bridge}),
            (r"/", IndexHandler),
        ],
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
