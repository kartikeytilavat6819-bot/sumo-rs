"""HTTP routes for the VISSIM-port engines (crates/vissim_w74/src/engine_api.rs).

Endpoints (POST a JSON object, get JSON back; OPTIONS for CORS)
  /vap          VapRunRequest   -> VapRunResponse       (handle_vap_run)
  /rbc          RbcRunRequest   -> [RbcStepResponse]    (handle_rbc_run)
  /pedestrians  {population, motion, request} -> PedestrianStepResponse
                                                        (handle_pedestrian_step)

The engine API is pure Rust with no transport, so, like standards.py, these
routes run an engine binary as a subprocess: ``<bin> <kind> -`` with the
request JSON on stdin, the response JSON on stdout, exit code != 0 on an
ApiError (its message on stderr). The binary comes from $VISSIM_ENGINE_BIN.

Usage, in server.py's Application route list:
    import engine_routes
    app = tornado.web.Application([...] + engine_routes.routes())
"""
import json
import os
import subprocess

import tornado.ioloop

from server import JsonHandler

DEFAULT_TIMEOUT_S = 30.0

KINDS = ("vap", "rbc", "pedestrians")


class EngineError(Exception):
    def __init__(self, code, message):
        super().__init__(message)
        self.code = code
        self.message = message


def run_engine(binary, kind, request, timeout=DEFAULT_TIMEOUT_S):
    """Run one engine request through the binary and return the parsed reply."""
    if not binary:
        raise EngineError("engine_unavailable",
                          "no engine binary configured; set VISSIM_ENGINE_BIN")
    command = (list(binary) if isinstance(binary, (list, tuple)) else [binary]) + [kind, "-"]
    try:
        completed = subprocess.run(command, input=json.dumps(request), capture_output=True,
                                   text=True, timeout=timeout)
    except OSError as error:
        raise EngineError("engine_unavailable", "cannot run the engine: %s" % (error,))
    except subprocess.TimeoutExpired:
        raise EngineError("engine_timeout", "%s took longer than %.0f s" % (kind, timeout))
    detail = (completed.stderr or "").strip().splitlines()
    if completed.returncode != 0:
        raise EngineError("engine_rejected", detail[-1] if detail else
                          "engine exited with code %d" % completed.returncode)
    try:
        return json.loads(completed.stdout or "")
    except ValueError:
        raise EngineError("engine_failed", "engine wrote no JSON reply%s"
                          % (": " + detail[-1] if detail else ""))


class EngineHandler(JsonHandler):
    """POST one engine request; stateless, so each call builds and runs a fresh runtime."""

    STATUS = {"bad_request": 400, "engine_rejected": 422, "engine_failed": 500,
              "engine_unavailable": 503, "engine_timeout": 504}

    def initialize(self, kind, binary):
        self.kind = kind
        self.binary = binary

    async def post(self):
        try:
            request = json.loads(self.request.body or b"{}")
        except ValueError:
            self.fail(400, "bad_json", "request body is not JSON")
            return
        if not isinstance(request, dict):
            self.fail(400, "bad_request", "request must be a JSON object")
            return
        loop = tornado.ioloop.IOLoop.current()
        try:
            reply = await loop.run_in_executor(None, run_engine, self.binary, self.kind, request)
        except EngineError as error:
            self.fail(self.STATUS.get(error.code, 500), error.code, error.message)
            return
        self.reply(200, reply)


def routes(binary=None):
    """Route tuples for tornado.web.Application."""
    binary = binary or os.environ.get("VISSIM_ENGINE_BIN")
    return [(r"/" + kind, EngineHandler, {"kind": kind, "binary": binary}) for kind in KINDS]
