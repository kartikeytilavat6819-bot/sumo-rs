"""Minimal TraCI client for the SUMO Lab bridge sidecar.

Only the commands the bridge needs are implemented: version, id list,
subscription, simulation step and traffic-light state.  The wire framing follows
`tools/oracle/traci_client.py` (the differential-oracle driver), so the bytes
match what the ported server in `crates/sumo_core/src/traci_server` parses.

Command and variable ids mirror `crates/utils/src/traci/traci_constants.rs`.
"""
import socket
import struct

CMD_GETVERSION = 0x00
CMD_SIMSTEP = 0x02
CMD_CLOSE = 0x7F

CMD_GET_VEHICLE_VARIABLE = 0xA4
CMD_GET_TL_VARIABLE = 0xA2
CMD_SET_TL_VARIABLE = 0xC2
CMD_SUBSCRIBE_TL_VARIABLE = 0xD2
CMD_SUBSCRIBE_VEHICLE_VARIABLE = 0xD4

TRACI_ID_LIST = 0x00
POSITION_2D = 0x01
POSITION_3D = 0x03
TYPE_UBYTE = 0x07
TYPE_BYTE = 0x08
TYPE_INTEGER = 0x09
TYPE_DOUBLE = 0x0B
TYPE_STRING = 0x0C
TYPE_STRINGLIST = 0x0E
TYPE_COMPOUND = 0x0F
TYPE_COLOR = 0x11

RTYPE_OK = 0x00

VAR_NAME = 0x1B
TL_RED_YELLOW_GREEN_STATE = 0x20
TL_CURRENT_PHASE = 0x28
VAR_POSITION3D = 0x39
VAR_SPEED = 0x40
VAR_ANGLE = 0x43
VAR_TYPE = 0x4F
VAR_ROAD_ID = 0x50
VAR_LANE_ID = 0x51
VAR_LANEPOSITION = 0x56
#: Seconds waited so far, aggregated over SUMO's waiting-time memory
#: (libsumo/Vehicle.cpp VAR_ACCUMULATED_WAITING_TIME -> getAccumulatedWaitingTime).
VAR_ACCUMULATED_WAITING_TIME = 0x87

#: Variables subscribed per vehicle; one set once per vehicle id.
VEHICLE_VARS = (
    VAR_POSITION3D,
    VAR_ANGLE,
    VAR_SPEED,
    VAR_TYPE,
    VAR_ROAD_ID,
    VAR_LANE_ID,
    VAR_LANEPOSITION,
    VAR_ACCUMULATED_WAITING_TIME,
)

#: Variables subscribed per traffic light.
TL_VARS = (VAR_NAME, TL_CURRENT_PHASE, TL_RED_YELLOW_GREEN_STATE)


class TraCIError(Exception):
    """Protocol error or an error status returned by the simulation."""


class Storage:
    """Big-endian reader over one TraCI message body."""

    def __init__(self, data):
        self.data = data
        self.pos = 0

    def take(self, n):
        if self.pos + n > len(self.data):
            raise TraCIError("unexpected end of TraCI message")
        chunk = self.data[self.pos:self.pos + n]
        self.pos += n
        return chunk

    def ubyte(self):
        return self.take(1)[0]

    def byte(self):
        value = self.ubyte()
        return value - 256 if value > 127 else value

    def int32(self):
        return struct.unpack("!i", self.take(4))[0]

    def double(self):
        return struct.unpack("!d", self.take(8))[0]

    def string(self):
        return self.take(self.int32()).decode("utf-8", "replace")

    def stringlist(self):
        return [self.string() for _ in range(self.int32())]


def read_value(storage, value_type):
    """Decode one typed TraCI value; unknown types abort instead of desyncing."""
    if value_type == TYPE_DOUBLE:
        return storage.double()
    if value_type == TYPE_INTEGER:
        return storage.int32()
    if value_type == TYPE_STRING:
        return storage.string()
    if value_type == TYPE_STRINGLIST:
        return storage.stringlist()
    if value_type == TYPE_BYTE:
        return storage.byte()
    if value_type == TYPE_UBYTE:
        return storage.ubyte()
    if value_type == POSITION_3D:
        return (storage.double(), storage.double(), storage.double())
    if value_type == POSITION_2D:
        return (storage.double(), storage.double())
    if value_type == TYPE_COLOR:
        return tuple(storage.ubyte() for _ in range(4))
    if value_type == TYPE_COMPOUND:
        return [read_value(storage, storage.ubyte()) for _ in range(storage.int32())]
    raise TraCIError("unsupported TraCI value type %d" % value_type)


def read_status(storage):
    """Read the leading status block of a response; raise on a non-OK result."""
    length = storage.ubyte()
    if length == 0:
        storage.int32()
    command = storage.ubyte()
    result = storage.ubyte()
    description = storage.string()
    if result != RTYPE_OK:
        raise TraCIError("command 0x%02x failed: %s" % (command, description))
    return command


def read_response_block(storage):
    """Read a get-response header and return (variable, object id, type)."""
    length = storage.ubyte()
    if length == 0:
        storage.int32()
    storage.ubyte()  # response command id
    variable = storage.ubyte()
    object_id = storage.string()
    return variable, object_id, storage.ubyte()


def parse_simstep(storage):
    """Parse a simulation-step response into [(object id, {variable: value})]."""
    read_status(storage)
    blocks = []
    for _ in range(storage.int32()):
        length = storage.ubyte()
        if length == 0:
            storage.int32()
        command = storage.ubyte()
        if not 0xE0 <= command <= 0xEF:
            # Context subscriptions are not used by the bridge; refusing them
            # keeps the reader from silently mistaking one for a plain reply.
            raise TraCIError("unexpected subscription response 0x%02x" % command)
        object_id = storage.string()
        values = {}
        for _ in range(storage.ubyte()):
            variable = storage.ubyte()
            ok = storage.ubyte() == RTYPE_OK
            value_type = storage.ubyte()
            value = read_value(storage, value_type)
            values[variable] = value if ok else None
        blocks.append((object_id, values))
    return blocks


class Client:
    """One TraCI connection to a running sumo."""

    def __init__(self, sock):
        self.sock = sock

    @classmethod
    def connect(cls, host, port, timeout=30.0):
        sock = socket.create_connection((host, port), timeout=timeout)
        sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        return cls(sock)

    def close(self):
        try:
            self.send(struct.pack("!BB", 2, CMD_CLOSE))
        except (OSError, TraCIError):
            pass
        finally:
            self.sock.close()

    def send(self, payload):
        self.sock.sendall(struct.pack("!i", len(payload) + 4) + payload)
        size = struct.unpack("!i", self._recv_exact(4))[0]
        return Storage(self._recv_exact(size - 4))

    def _recv_exact(self, size):
        out = b""
        while len(out) < size:
            part = self.sock.recv(size - len(out))
            if not part:
                raise TraCIError("connection closed by sumo")
            out += part
        return out

    def version(self):
        """CMD_GETVERSION answers [length][command][string], with no status block."""
        storage = self.send(struct.pack("!BB", 2, CMD_GETVERSION))
        length = storage.ubyte()
        if length == 0:
            storage.int32()
        storage.ubyte()  # response command id
        return storage.string()

    def get_id_list(self, domain):
        body = struct.pack("!BBi", domain, TRACI_ID_LIST, 0)
        storage = self.send(struct.pack("!B", len(body) + 1) + body)
        read_status(storage)
        _, _, value_type = read_response_block(storage)
        return read_value(storage, value_type)

    def subscribe(self, domain, object_id, begin, end, variables):
        encoded = object_id.encode()
        body = struct.pack("!B", domain)
        body += struct.pack("!dd", begin, end)
        body += struct.pack("!i", len(encoded)) + encoded
        body += bytes([len(variables)]) + bytes(variables)
        read_status(self.send(struct.pack("!B", len(body) + 1) + body))

    def simulation_step(self, target_time):
        return parse_simstep(self.send(struct.pack("!BBd", 10, CMD_SIMSTEP, target_time)))

    def set_tls_state(self, tls_id, state):
        encoded_id = tls_id.encode()
        encoded_state = state.encode()
        body = struct.pack("!BB", CMD_SET_TL_VARIABLE, TL_RED_YELLOW_GREEN_STATE)
        body += struct.pack("!i", len(encoded_id)) + encoded_id
        body += struct.pack("!Bi", TYPE_STRING, len(encoded_state)) + encoded_state
        read_status(self.send(struct.pack("!B", len(body) + 1) + body))
