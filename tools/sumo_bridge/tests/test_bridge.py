"""Tests for the SUMO bridge sidecar.

Run from the repository root:
    python -m unittest discover -s tools/sumo_bridge/tests

Only stdlib + tornado are required.  The end-to-end test is skipped unless
SUMO_BIN and NETCONVERT_BIN point at built binaries.
"""
import json
import os
import struct
import sys
import tempfile
import time
import unittest
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
BRIDGE_DIR = os.path.dirname(HERE)
sys.path.insert(0, BRIDGE_DIR)

import scenario  # noqa: E402
import session  # noqa: E402
import traci_client  # noqa: E402
import server  # noqa: E402

SAMPLE = os.path.join(BRIDGE_DIR, "samples", "ma-intersection.json")


def sample():
    with open(SAMPLE, "r", encoding="utf-8") as handle:
        return json.load(handle)


def status_block(command):
    """A TraCI status response, matched to TraCIServer::writeStatusCmd."""
    return struct.pack("!BBBi", 7, command, 0x00, 0)


class CompileTest(unittest.TestCase):
    def test_num_has_no_trailing_zero_or_exponent(self):
        self.assertEqual(scenario.num(150.0), "150")
        self.assertEqual(scenario.num(3.5), "3.5")
        self.assertEqual(scenario.num(-0.0000001), "0")

    def test_nodes_xml_marks_signal_nodes(self):
        xml = scenario.nodes_xml(sample())
        self.assertIn('<node id="center" x="0" y="0" type="traffic_light"/>', xml)
        self.assertIn('<node id="west" x="-150" y="0"/>', xml)

    def test_edges_xml_carries_lane_count_and_widths(self):
        xml = scenario.edges_xml(sample())
        self.assertIn(
            '<edge id="west_in" from="west" to="center" numLanes="2" speed="13.89">', xml)
        self.assertIn('<lane index="1" width="3.5"/>', xml)

    def test_edge_without_lanes_is_rejected(self):
        document = sample()
        document["road"]["edges"][0]["lanes"] = []
        with self.assertRaises(scenario.CompileError):
            scenario.edges_xml(document)

    def test_routes_xml_emits_vtypes_and_flows(self):
        xml = scenario.routes_xml(sample())
        self.assertIn('<vType id="bus" vClass="bus" length="12"/>', xml)
        self.assertIn(
            '<flow id="eb" type="passenger" from="west_in" to="east_out" '
            'begin="0" end="600" number="150"/>', xml)

    def test_zero_count_flow_is_skipped(self):
        document = sample()
        document["demand"]["flows"] = [dict(document["demand"]["flows"][0], count=0)]
        self.assertNotIn("<flow", scenario.routes_xml(document))

    def test_non_positive_interval_is_rejected(self):
        document = sample()
        document["demand"]["flows"][0]["interval_s"] = 0.0
        with self.assertRaises(scenario.CompileError):
            scenario.routes_xml(document)

    def test_unsupported_schema_version_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "scenario.json")
            with open(path, "w", encoding="utf-8") as handle:
                json.dump(dict(sample(), schema_version=2), handle)
            with self.assertRaises(scenario.CompileError):
                scenario.load_scenario(path)

    def test_compile_network_runs_netconvert_and_writes_both_inputs(self):
        commands = []

        def fake_run_tool(command):
            commands.append(command)
            with open(command[-1], "w", encoding="utf-8") as handle:
                handle.write("<net/>")

        with tempfile.TemporaryDirectory() as tmp, \
                mock.patch.object(scenario, "run_tool", fake_run_tool):
            paths = scenario.compile_scenario(sample(), "netconvert", tmp)
            self.assertTrue(os.path.exists(paths["net"]))
            self.assertTrue(os.path.exists(paths["routes"]))
        command = commands[0]
        self.assertEqual(command[0], "netconvert")
        self.assertIn("--node-files", command)
        self.assertIn("--edge-files", command)

    def test_run_tool_reports_a_non_zero_exit(self):
        with self.assertRaises(scenario.CompileError):
            scenario.run_tool([sys.executable, "-c", "import sys; sys.exit(3)"])

    def test_scenario_hash_is_canonical_and_content_addressed(self):
        document = sample()
        digest = scenario.scenario_hash(document)
        self.assertEqual(len(digest), 64)
        self.assertEqual(digest, scenario.scenario_hash(json.loads(json.dumps(document))))
        reordered = {key: document[key] for key in reversed(list(document))}
        self.assertEqual(digest, scenario.scenario_hash(reordered))
        document["demand"]["flows"][0]["count"] += 1
        self.assertNotEqual(digest, scenario.scenario_hash(document))

    def test_canonical_json_sorts_keys_and_drops_padding(self):
        self.assertEqual(scenario.canonical_json({"b": 1, "a": [1.5]}), '{"a":[1.5],"b":1}')


class TraCIProtocolTest(unittest.TestCase):
    def subscription_block(self, command, object_id, values):
        body = bytes([command]) + struct.pack("!i", len(object_id)) + object_id.encode()
        body += bytes([len(values)])
        for variable, encoded in values:
            body += bytes([variable, 0x00]) + encoded
        block = struct.pack("!B", 0) + struct.pack("!i", len(body) + 4) + body
        return block

    def test_parse_simstep_reads_vehicle_and_light_blocks(self):
        vehicle = self.subscription_block(
            traci_client.CMD_SUBSCRIBE_VEHICLE_VARIABLE + 0x10, "veh0", [
                (traci_client.VAR_POSITION3D, b"\x03" + struct.pack("!ddd", 1.0, 2.0, 0.0)),
                (traci_client.VAR_SPEED, b"\x0b" + struct.pack("!d", 8.5)),
                (traci_client.VAR_LANE_ID, b"\x0c" + struct.pack("!i", 6) + b"east_0"),
            ])
        light = self.subscription_block(
            traci_client.CMD_SUBSCRIBE_TL_VARIABLE + 0x10, "center", [
                (traci_client.TL_CURRENT_PHASE, b"\x09" + struct.pack("!i", 2)),
                (traci_client.TL_RED_YELLOW_GREEN_STATE, b"\x0c" + struct.pack("!i", 2) + b"Gr"),
            ])
        body = status_block(traci_client.CMD_SIMSTEP)
        body += struct.pack("!i", 2) + vehicle + light

        blocks = traci_client.parse_simstep(traci_client.Storage(body))
        self.assertEqual(blocks[0][0], "veh0")
        self.assertEqual(blocks[0][1][traci_client.VAR_POSITION3D], (1.0, 2.0, 0.0))
        self.assertEqual(blocks[0][1][traci_client.VAR_SPEED], 8.5)
        self.assertEqual(blocks[0][1][traci_client.VAR_LANE_ID], "east_0")
        self.assertEqual(blocks[1][1][traci_client.TL_CURRENT_PHASE], 2)
        self.assertEqual(blocks[1][1][traci_client.TL_RED_YELLOW_GREEN_STATE], "Gr")

    def test_error_status_raises(self):
        body = struct.pack("!BBBi", 11, traci_client.CMD_SIMSTEP, 1, 4) + b"nope"
        with self.assertRaises(traci_client.TraCIError):
            traci_client.parse_simstep(traci_client.Storage(body))

    def test_unknown_value_type_raises(self):
        with self.assertRaises(traci_client.TraCIError):
            traci_client.read_value(traci_client.Storage(b""), 0x7E)

    def test_subscribe_payload_matches_the_server_framing(self):
        sent = []
        ok_status = status_block(0x00)
        client = traci_client.Client(None)

        def fake_send(payload):
            sent.append(payload)
            return traci_client.Storage(ok_status)

        client.send = fake_send
        client.subscribe(traci_client.CMD_SUBSCRIBE_VEHICLE_VARIABLE, "v1", 0.0, 600.0,
                         (traci_client.VAR_SPEED,))
        payload = sent[0]
        # The leading length byte counts the whole payload, itself included.
        self.assertEqual(payload[0], len(payload))
        body = payload[1:]
        self.assertEqual(body[0], traci_client.CMD_SUBSCRIBE_VEHICLE_VARIABLE)
        self.assertEqual(body[1:17], struct.pack("!dd", 0.0, 600.0))
        self.assertEqual(body[17:21], struct.pack("!i", 2))
        self.assertEqual(body[21:23], b"v1")
        self.assertEqual(body[23], 1)
        self.assertEqual(body[24], traci_client.VAR_SPEED)


class SnapshotTest(unittest.TestCase):
    def test_snapshot_matches_contract_and_is_sorted(self):
        vehicle_blocks = [
            ("b", {traci_client.VAR_POSITION3D: (1.0, 2.0, 0.0),
                   traci_client.VAR_ANGLE: 90.0, traci_client.VAR_SPEED: 3.0,
                   traci_client.VAR_TYPE: "car", traci_client.VAR_ROAD_ID: "e",
                   traci_client.VAR_LANE_ID: "e_0", traci_client.VAR_LANEPOSITION: 4.0,
                   traci_client.VAR_ACCUMULATED_WAITING_TIME: 12.34}),
            ("a", {traci_client.VAR_POSITION3D: (0.0, 0.0, 0.0)}),
        ]
        light_blocks = [
            ("z", {traci_client.TL_CURRENT_PHASE: 1, traci_client.VAR_NAME: "ns",
                   traci_client.TL_RED_YELLOW_GREEN_STATE: "GGrr"}),
        ]
        snapshot = session.build_snapshot(1500, vehicle_blocks, light_blocks)
        self.assertEqual(list(snapshot), ["schemaVersion", "simTimeMs", "vehicles", "trafficLights"])
        self.assertEqual(snapshot["schemaVersion"], 2)
        self.assertEqual(snapshot["simTimeMs"], 1500)
        self.assertEqual([vehicle["id"] for vehicle in snapshot["vehicles"]], ["a", "b"])
        self.assertEqual(snapshot["vehicles"][1], {
            "id": "b", "typeId": "car", "x": 1.0, "y": 2.0, "angleDeg": 90.0,
            "speedMps": 3.0, "roadId": "e", "laneId": "e_0", "lanePositionM": 4.0,
            "waitingTimeS": 12.3,
        })
        self.assertEqual(snapshot["trafficLights"], [
            {"id": "z", "phaseIndex": 1, "phaseName": "ns", "state": "GGrr"}])

    def test_waiting_time_is_absent_when_sumo_does_not_report_it(self):
        blocks = [("a", {traci_client.VAR_POSITION3D: (0.0, 0.0, 0.0),
                         traci_client.VAR_ACCUMULATED_WAITING_TIME: None})]
        vehicle = session.build_snapshot(1000, blocks, [])["vehicles"][0]
        self.assertNotIn("waitingTimeS", vehicle)

    def test_zero_waiting_time_is_reported_rather_than_dropped(self):
        blocks = [("a", {traci_client.VAR_POSITION3D: (0.0, 0.0, 0.0),
                         traci_client.VAR_ACCUMULATED_WAITING_TIME: 0.0})]
        vehicle = session.build_snapshot(1000, blocks, [])["vehicles"][0]
        self.assertEqual(vehicle["waitingTimeS"], 0.0)

    def test_waiting_time_is_subscribed_with_the_vehicle_variables(self):
        self.assertIn(traci_client.VAR_ACCUMULATED_WAITING_TIME,
                      traci_client.VEHICLE_VARS)
        self.assertEqual(traci_client.VAR_ACCUMULATED_WAITING_TIME, 0x87)


class SessionCommandTest(unittest.TestCase):
    def make_session(self):
        return session.Session("net.xml", "routes.xml", "sumo", 0.0, 600.0, 1.0, 42)

    def with_snapshot(self, test_session):
        test_session._state = "paused"
        test_session._snapshot = {"trafficLights": [{"id": "center", "state": "GGrr"}]}
        return test_session

    def test_signal_state_accepted_when_length_matches(self):
        test_session = self.with_snapshot(self.make_session())
        test_session.set_signal("center", "rrGG")
        self.assertEqual(test_session._pending_signal, ("center", "rrGG"))

    def test_signal_wrong_length_rejected(self):
        test_session = self.with_snapshot(self.make_session())
        with self.assertRaises(session.CommandError) as caught:
            test_session.set_signal("center", "GGr")
        self.assertEqual(caught.exception.code, "invalid_signal")

    def test_signal_bad_character_rejected(self):
        test_session = self.with_snapshot(self.make_session())
        with self.assertRaises(session.CommandError) as caught:
            test_session.set_signal("center", "Gxrr")
        self.assertEqual(caught.exception.code, "invalid_signal")

    def test_signal_unknown_id_rejected(self):
        test_session = self.with_snapshot(self.make_session())
        with self.assertRaises(session.CommandError) as caught:
            test_session.set_signal("nope", "GGrr")
        self.assertEqual(caught.exception.code, "unknown_signal")

    def test_signal_before_first_snapshot_is_not_ready(self):
        with self.assertRaises(session.CommandError) as caught:
            self.make_session().set_signal("center", "GGrr")
        self.assertEqual(caught.exception.code, "not_ready")

    def test_step_must_be_a_positive_int(self):
        test_session = self.make_session()
        for bad in (0, -1, 1.5, "1", True, session.MAX_STEPS_PER_COMMAND + 1):
            with self.assertRaises(session.CommandError) as caught:
                test_session.step(bad)
            self.assertEqual(caught.exception.code, "invalid_steps")

    def test_commands_after_the_run_ended_are_refused(self):
        test_session = self.make_session()
        test_session._state = "finished"
        for call in (test_session.play, test_session.pause, lambda: test_session.step(1)):
            with self.assertRaises(session.CommandError) as caught:
                call()
            self.assertEqual(caught.exception.code, "run_finished")

    def test_status_reports_the_contract_fields(self):
        status = self.make_session().status()
        # The status frame has its own version; the snapshot bump does not move it.
        self.assertEqual(status["schemaVersion"], 1)
        self.assertEqual(status["state"], "loading")
        self.assertEqual(status["endTimeMs"], 600000)
        self.assertEqual(status["seed"], 42)
        self.assertIsNone(status["scenarioHash"])

    def test_status_carries_the_scenario_hash_for_result_identity(self):
        run = session.Session("net.xml", "routes.xml", "sumo", 0.0, 600.0, 1.0, 7,
                              scenario_hash="deadbeef")
        self.assertEqual(run.status()["scenarioHash"], "deadbeef")
        self.assertEqual(run.status()["seed"], 7)

    def test_sumo_command_sets_traci_and_step_options(self):
        command = session.sumo_command("sumo", "n.xml", "r.xml", 0.0, 0.5, 7, 9000)
        self.assertIn("--remote-port", command)
        self.assertIn("9000", command)
        self.assertEqual(command[command.index("--step-length") + 1], "0.5")
        self.assertEqual(command[command.index("--seed") + 1], "7")


class BridgeCommandTest(unittest.TestCase):
    def make_bridge(self):
        return server.Bridge.__new__(server.Bridge)

    def test_hello_accepts_current_version(self):
        bridge = self.make_bridge()
        reply = bridge._hello({"schemaVersion": 2})
        self.assertEqual(reply, {"type": "ack", "command": "hello", "schemaVersion": 2})

    def test_hello_still_accepts_a_v1_client(self):
        bridge = self.make_bridge()
        reply = bridge._hello({"schemaVersion": 1})
        self.assertEqual(reply, {"type": "ack", "command": "hello", "schemaVersion": 2})

    def test_hello_rejects_newer_version(self):
        bridge = self.make_bridge()
        with self.assertRaises(server.CommandError) as caught:
            bridge._hello({"schemaVersion": 3})
        self.assertEqual(caught.exception.code, "unsupported_schema_version")

    def test_hello_rejects_missing_version(self):
        bridge = self.make_bridge()
        with self.assertRaises(server.CommandError):
            bridge._hello({})

    def test_unknown_command_type_is_refused(self):
        bridge = self.make_bridge()
        with self.assertRaises(server.CommandError) as caught:
            bridge.command({"type": "teleport"})
        self.assertEqual(caught.exception.code, "bad_command")

    def test_non_object_message_is_refused(self):
        bridge = self.make_bridge()
        with self.assertRaises(server.CommandError) as caught:
            bridge.command(["play"])
        self.assertEqual(caught.exception.code, "bad_command")

    def test_play_forwards_to_the_session(self):
        bridge = self.make_bridge()
        bridge.session = mock.Mock()
        bridge.command({"type": "play"})
        self.assertTrue(bridge.session.play.called)

    def test_step_forwards_the_count(self):
        bridge = self.make_bridge()
        bridge.session = mock.Mock()
        bridge.command({"type": "step", "steps": 3})
        bridge.session.step.assert_called_once_with(3)

    def test_signal_forwards_id_and_state(self):
        bridge = self.make_bridge()
        bridge.session = mock.Mock()
        bridge.command({"type": "signal", "signalId": "center", "state": "GGrr"})
        bridge.session.set_signal.assert_called_once_with("center", "GGrr")


@unittest.skipUnless(
    os.environ.get("SUMO_BIN") and os.environ.get("NETCONVERT_BIN"),
    "set SUMO_BIN and NETCONVERT_BIN to run the end-to-end test")
class EndToEndTest(unittest.TestCase):
    """Compile the sample, run sumo, step twice, then stop."""

    def test_streams_a_snapshot_with_vehicles_and_a_signal(self):
        document = sample()
        document["simulation"]["end_s"] = 240.0
        out_dir = tempfile.mkdtemp(prefix="sumo-bridge-test-")
        files = scenario.compile_scenario(
            document, os.environ["NETCONVERT_BIN"], out_dir)
        snapshots = []
        statuses = []
        run = session.Session(
            files["net"], files["routes"], os.environ["SUMO_BIN"],
            document["simulation"]["begin_s"], document["simulation"]["end_s"],
            document["simulation"]["step_s"], document["simulation"]["random_seed"],
            on_snapshot=snapshots.append, on_status=statuses.append, speed=1000.0)
        run.start(server.free_port())
        try:
            run.play()
            deadline = time.monotonic() + 60.0
            while len(snapshots) < 20 and time.monotonic() < deadline:
                time.sleep(0.1)
            self.assertTrue(snapshots, "no snapshot arrived: %s" % (statuses[-1:],))
            latest = snapshots[-1]
            self.assertEqual(latest["schemaVersion"], 2)
            self.assertTrue(latest["trafficLights"])
            self.assertTrue(any(light["state"] for light in latest["trafficLights"]))
            self.assertTrue(any(snapshot["vehicles"] for snapshot in snapshots))
            self.assertEqual(run.status()["state"], "running")
        finally:
            run.stop()


if __name__ == "__main__":
    unittest.main()
