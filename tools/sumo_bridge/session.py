"""Drive one SUMO run over TraCI and turn every step into a Snapshot v2 message.

Snapshots follow the P11 contract in `crates/sumo_api/README.md`: one complete
payload per step, metres/m/s/degrees/milliseconds/seconds, camelCase keys.
Vehicle and traffic-light state is read with TraCI subscriptions because the
`--fcd-output` file is buffered by the output device and cannot be tailed step
by step; the field set is the same per-step floating-car data.
"""
import subprocess
import tempfile
import threading
import time

from traci_client import (
    CMD_GET_TL_VARIABLE,
    CMD_GET_VEHICLE_VARIABLE,
    CMD_SUBSCRIBE_TL_VARIABLE,
    CMD_SUBSCRIBE_VEHICLE_VARIABLE,
    TL_CURRENT_PHASE,
    TL_RED_YELLOW_GREEN_STATE,
    VAR_ACCUMULATED_WAITING_TIME,
    VAR_ANGLE,
    VAR_LANE_ID,
    VAR_LANEPOSITION,
    VAR_NAME,
    VAR_POSITION3D,
    VAR_ROAD_ID,
    VAR_SPEED,
    VAR_TYPE,
    VEHICLE_VARS,
    TL_VARS,
    Client,
    TraCIError,
)

#: Version of the snapshot payload; clients reject anything newer (A13).
SNAPSHOT_SCHEMA_VERSION = 2

#: Version of the status frame; the snapshot bump does not change it.
STATUS_SCHEMA_VERSION = 1

#: Characters SUMO accepts in a traffic-light state string.
ALLOWED_STATE_CHARS = frozenset("rgyGouO")

MAX_STEPS_PER_COMMAND = 10000


class CommandError(Exception):
    """A rejected command; `code` is stable for the browser to switch on."""

    def __init__(self, code, message):
        super().__init__(message)
        self.code = code
        self.message = message


def build_snapshot(sim_time_ms, vehicle_blocks, light_blocks):
    """Build a Snapshot v2 payload from TraCI subscription results."""
    vehicles = []
    for object_id, values in vehicle_blocks:
        position = values.get(VAR_POSITION3D) or (0.0, 0.0, 0.0)
        vehicle = {
            "id": object_id,
            "typeId": values.get(VAR_TYPE) or "",
            "x": position[0],
            "y": position[1],
            "angleDeg": values.get(VAR_ANGLE) or 0.0,
            "speedMps": values.get(VAR_SPEED) or 0.0,
            "roadId": values.get(VAR_ROAD_ID) or "",
            "laneId": values.get(VAR_LANE_ID) or "",
            "lanePositionM": values.get(VAR_LANEPOSITION) or 0.0,
        }
        # 0.0 is a real waiting time, so only a missing value omits the field.
        waiting_time = values.get(VAR_ACCUMULATED_WAITING_TIME)
        if waiting_time is not None:
            vehicle["waitingTimeS"] = round(float(waiting_time), 1)
        vehicles.append(vehicle)
    # determinism: subscription order follows SUMO's vehicle container; sort so
    # the same run always serializes the same snapshot.
    vehicles.sort(key=lambda vehicle: vehicle["id"])

    lights = []
    for object_id, values in light_blocks:
        lights.append({
            "id": object_id,
            "phaseIndex": int(values.get(TL_CURRENT_PHASE) or 0),
            "phaseName": values.get(VAR_NAME) or "",
            "state": values.get(TL_RED_YELLOW_GREEN_STATE) or "",
        })
    lights.sort(key=lambda light: light["id"])
    return {
        "schemaVersion": SNAPSHOT_SCHEMA_VERSION,
        "simTimeMs": sim_time_ms,
        "vehicles": vehicles,
        "trafficLights": lights,
    }


class Session:
    """One sumo process plus the step loop that publishes its snapshots."""

    def __init__(self, net_file, route_file, sumo_bin, begin_s, end_s, step_s, seed,
                 on_snapshot=None, on_status=None, speed=1.0, host="127.0.0.1",
                 scenario_hash=None):
        self.net_file = net_file
        self.route_file = route_file
        self.sumo_bin = sumo_bin
        self.begin_s = float(begin_s)
        self.end_s = float(end_s)
        self.step_s = float(step_s)
        self.seed = int(seed)
        self.scenario_hash = scenario_hash
        self.speed = float(speed)
        self.host = host
        if self.step_s <= 0:
            raise ValueError("step_s must be positive")
        if self.end_s <= self.begin_s:
            raise ValueError("end_s must be after begin_s")

        self._on_snapshot = on_snapshot
        self._on_status = on_status
        self._lock = threading.Lock()
        self._wake = threading.Condition(self._lock)
        self._state = "loading"
        self._error = None
        self._time = self.begin_s
        self._mode = "paused"
        self._pending_steps = 0
        self._pending_signal = None
        self._snapshot = None
        self._client = None
        self._process = None
        self._log = None
        self._thread = None
        self._stop = False

    # -- lifecycle ---------------------------------------------------------
    def start(self, remote_port):
        self._log = tempfile.TemporaryFile(mode="w+")
        self._process = subprocess.Popen(
            sumo_command(self.sumo_bin, self.net_file, self.route_file, self.begin_s,
                         self.step_s, self.seed, remote_port),
            stdout=subprocess.DEVNULL, stderr=self._log, text=True,
        )
        self._thread = threading.Thread(target=self._run, args=(remote_port,), daemon=True)
        self._thread.start()
        return self

    def stop(self):
        with self._wake:
            self._stop = True
            self._wake.notify_all()
        if self._thread is not None:
            self._thread.join(timeout=10)
        if self._client is not None:
            self._client.close()
            self._client = None
        if self._process is not None and self._process.poll() is None:
            self._process.terminate()
            try:
                self._process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self._process.kill()
        self._process = None

    # -- commands ----------------------------------------------------------
    def play(self):
        with self._wake:
            self._require_active()
            self._mode = "running"
            self._wake.notify_all()

    def pause(self):
        with self._wake:
            self._require_active()
            self._mode = "paused"
            self._wake.notify_all()

    def step(self, steps=1):
        if not isinstance(steps, int) or isinstance(steps, bool):
            raise CommandError("invalid_steps", "steps must be an integer")
        if not 1 <= steps <= MAX_STEPS_PER_COMMAND:
            raise CommandError(
                "invalid_steps", "steps must be between 1 and %d" % MAX_STEPS_PER_COMMAND)
        with self._wake:
            self._require_active()
            self._pending_steps += steps
            self._wake.notify_all()

    def set_signal(self, signal_id, state):
        if not isinstance(signal_id, str) or not signal_id:
            raise CommandError("invalid_signal", "signalId must be a non-empty string")
        if not isinstance(state, str):
            raise CommandError("invalid_signal", "state must be a string")
        with self._lock:
            self._require_active()
            if self._snapshot is None:
                raise CommandError("not_ready", "no snapshot yet")
            known = {light["id"]: light["state"] for light in
                     self._snapshot["trafficLights"]}
            if signal_id not in known:
                raise CommandError("unknown_signal", "no traffic light named %r" % signal_id)
            if len(state) != len(known[signal_id]):
                raise CommandError(
                    "invalid_signal",
                    "state for %r must have %d characters, got %d"
                    % (signal_id, len(known[signal_id]), len(state)))
            if set(state) - ALLOWED_STATE_CHARS:
                raise CommandError(
                    "invalid_signal",
                    "state may only contain r, y, g, G, o, O, u")
            # Applied before the next step: the socket belongs to the step thread.
            self._pending_signal = (signal_id, state)

    def snapshot(self):
        with self._lock:
            return self._snapshot

    def status(self):
        with self._lock:
            return {
                "type": "status",
                "schemaVersion": STATUS_SCHEMA_VERSION,
                "state": self._state,
                "simTimeMs": int(round(self._time * 1000)),
                "beginTimeMs": int(round(self.begin_s * 1000)),
                "endTimeMs": int(round(self.end_s * 1000)),
                "stepMs": int(round(self.step_s * 1000)),
                "speed": self.speed,
                "error": self._error,
                # Run identity for the results rows (MVP spec section 9).
                "seed": self.seed,
                "scenarioHash": self.scenario_hash,
            }

    # -- internals ---------------------------------------------------------
    def _require_active(self):
        if self._state in ("finished", "error"):
            raise CommandError("run_finished", "the run is %s" % self._state)

    def _set_state(self, state, error=None):
        with self._lock:
            self._state = state
            self._error = error
        self._notify_status()

    def _notify_status(self):
        if self._on_status is not None:
            self._on_status(self.status())

    def _publish(self, snapshot):
        with self._lock:
            self._snapshot = snapshot
        if self._on_snapshot is not None:
            self._on_snapshot(snapshot)

    def _connect(self, remote_port):
        deadline = time.monotonic() + 30.0
        while True:
            try:
                return Client.connect(self.host, remote_port, timeout=10.0)
            except OSError:
                if time.monotonic() > deadline:
                    raise
                time.sleep(0.05)

    def _run(self, remote_port):
        subscribed = set()
        try:
            self._client = self._connect(remote_port)
            self._client.version()
            for tls_id in self._client.get_id_list(CMD_GET_TL_VARIABLE):
                self._client.subscribe(
                    CMD_SUBSCRIBE_TL_VARIABLE, tls_id, self._time, self.end_s, TL_VARS)
            self._set_state("running")
            while True:
                with self._wake:
                    if self._stop:
                        break
                    if self._mode != "running" and self._pending_steps == 0:
                        self._wake.wait(0.2)
                        continue
                    running = self._mode == "running"
                if self._process.poll() is not None:
                    self._finish("error", _log_tail(self._log))
                    break
                target = self._time + self.step_s
                if target > self.end_s + 1e-9:
                    self._finish("finished")
                    break
                started = time.monotonic()
                self._step_once(target, subscribed)
                if not running:
                    with self._wake:
                        self._pending_steps = max(0, self._pending_steps - 1)
                else:
                    self._pace(started)
        except (TraCIError, OSError) as error:
            self._finish("error", str(error))
        except Exception as error:  # keep the process usable, report the reason
            self._finish("error", "%s: %s" % (type(error).__name__, error))
        finally:
            if self._client is not None:
                self._client.close()
            with self._lock:
                self._client = None

    def _step_once(self, target, subscribed):
        with self._lock:
            pending_signal, self._pending_signal = self._pending_signal, None
        client = self._client
        if pending_signal is not None:
            client.set_tls_state(*pending_signal)
        blocks = client.simulation_step(target)
        # Discover vehicles that departed since the last step; they appear in
        # the snapshot from the following step.
        ids = client.get_id_list(CMD_GET_VEHICLE_VARIABLE)
        for vehicle_id in ids:
            if vehicle_id not in subscribed:
                client.subscribe(
                    CMD_SUBSCRIBE_VEHICLE_VARIABLE, vehicle_id, target, self.end_s, VEHICLE_VARS)
        subscribed.clear()
        subscribed.update(ids)

        vehicles = []
        lights = []
        for object_id, values in blocks:
            if VAR_POSITION3D in values and values[VAR_POSITION3D] is not None:
                vehicles.append((object_id, values))
            elif TL_RED_YELLOW_GREEN_STATE in values:
                lights.append((object_id, values))
        with self._lock:
            self._time = target
        self._publish(build_snapshot(int(round(target * 1000)), vehicles, lights))

    def _pace(self, started):
        budget = self.step_s / self.speed if self.speed > 0 else 0.0
        remaining = budget - (time.monotonic() - started)
        if remaining > 0:
            with self._wake:
                if not self._stop:
                    self._wake.wait(remaining)

    def _finish(self, state, error=None):
        self._set_state(state, error)


def _log_tail(log):
    """Last line sumo wrote to stderr, used as the run's terminal error text."""
    try:
        log.flush()
        log.seek(0, 2)
        size = log.tell()
        log.seek(max(0, size - 2000))
        text = log.read().strip()
    except (OSError, ValueError):
        return "sumo exited"
    return text.splitlines()[-1] if text else "sumo exited"


def sumo_command(sumo_bin, net_file, route_file, begin_s, step_s, seed, remote_port):
    """The sumo command line the bridge runs; TraCI drives stepping."""
    return [
        sumo_bin,
        "--net-file", net_file,
        "--route-files", route_file,
        "--begin", str(begin_s),
        "--step-length", str(step_s),
        "--seed", str(seed),
        "--remote-port", str(remote_port),
        "--no-step-log", "true",
        "--duration-log.statistics", "false",
    ]
