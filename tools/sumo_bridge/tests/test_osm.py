"""OpenStreetMap extract -> study scenario. Values come from the fixtures' own tags."""
import json
import logging
import math
import os
import sys
import unittest
from unittest import mock

import tornado.testing
import tornado.web

# 4xx responses are part of these tests; don't print an access line for each.
logging.getLogger("tornado.access").setLevel(logging.CRITICAL)

# The bridge modules import each other by bare name, like server.py does.
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

import osm  # noqa: E402
import server  # noqa: E402
from scenario import validate_scenario  # noqa: E402

LAT, LON = 42.3600, -71.0900
M_PER_DEG = 111_320.0


def offset(lat, lon, north_m, east_m):
    return (
        lat + north_m / M_PER_DEG,
        lon + east_m / (M_PER_DEG * math.cos(math.radians(lat))),
    )


def node_xml(node_id, lat, lon, tags=None):
    body = "".join('<tag k="%s" v="%s"/>' % item for item in (tags or {}).items())
    return '<node id="%s" lat="%.7f" lon="%.7f">%s</node>' % (node_id, lat, lon, body)


def way_xml(way_id, refs, tags):
    body = "".join('<nd ref="%s"/>' % ref for ref in refs)
    body += "".join('<tag k="%s" v="%s"/>' % item for item in tags.items())
    return '<way id="%s">%s</way>' % (way_id, body)


def four_way_extract(oneway=None):
    """A signalised cross: a 4-lane primary north-south and a 2-lane secondary east-west."""
    positions = {
        "south_far": offset(LAT, LON, -300, 0),
        "south": offset(LAT, LON, -100, 0),
        "centre": (LAT, LON),
        "north": offset(LAT, LON, 100, 0),
        "north_far": offset(LAT, LON, 300, 0),
        "west_far": offset(LAT, LON, 0, -300),
        "west": offset(LAT, LON, 0, -100),
        "east": offset(LAT, LON, 0, 100),
        "east_far": offset(LAT, LON, 0, 300),
    }
    nodes = [
        node_xml("centre", LAT, LON, {"highway": "traffic_signals"}),
    ]
    for name, (lat, lon) in positions.items():
        if name != "centre":
            nodes.append(node_xml(name, lat, lon))
    primary = {
        "highway": "primary",
        "name": "Massachusetts Avenue",
        "lanes": "4",
        "maxspeed": "30 mph",
        "cycleway:right": "lane",
    }
    secondary = {"highway": "secondary", "name": "Vassar Street", "lanes": "2", "maxspeed": "25 mph"}
    if oneway:
        primary["oneway"] = oneway
    ways = [
        way_xml("north_south", ["south_far", "south", "centre", "north", "north_far"], primary),
        way_xml("east_west", ["west_far", "west", "centre", "east", "east_far"], secondary),
    ]
    return "<osm version=\"0.6\">%s%s</osm>" % ("".join(nodes), "".join(ways))


class SurveyTest(unittest.TestCase):
    def test_lists_the_signalised_cross_with_four_approaches(self):
        nodes, ways = osm.parse_osm(four_way_extract())
        found = osm.survey(nodes, ways, LAT, LON, 400)
        self.assertEqual(len(found), 1)
        junction = found[0]
        self.assertEqual(junction["id"], "centre")
        self.assertEqual(junction["approaches"], 4)
        self.assertEqual(junction["classes"], ["primary", "secondary"])
        self.assertEqual(junction["name"], "Massachusetts Avenue / Vassar Street")
        self.assertTrue(junction["signals"])
        self.assertLess(junction["distanceM"], 1.0)

    def test_ignores_junctions_outside_the_radius(self):
        nodes, ways = osm.parse_osm(four_way_extract())
        far_lat, far_lon = offset(LAT, LON, 1500, 0)
        self.assertEqual(osm.survey(nodes, ways, far_lat, far_lon, 400), [])

    def test_bbox_is_capped_and_contains_the_point(self):
        left, bottom, right, top = osm.bbox_for(LAT, LON, 10_000)
        self.assertLess(left, LON)
        self.assertGreater(right, LON)
        self.assertLess(bottom, LAT)
        self.assertGreater(top, LAT)
        self.assertLess(top - bottom, 800 / M_PER_DEG * 2 + 1e-6)


class ScenarioTest(unittest.TestCase):
    def setUp(self):
        self.nodes, self.ways = osm.parse_osm(four_way_extract())
        self.document, self.source = osm.build_scenario(self.nodes, self.ways, "centre", LAT, LON, "Kendall")

    def test_document_passes_the_bridge_validator(self):
        self.assertEqual(validate_scenario(self.document), [])
        self.assertEqual(self.document["name"], "Kendall")
        self.assertEqual(self.document["simulation"]["end_s"], 600.0)

    def test_one_inbound_and_one_outbound_edge_per_approach(self):
        ids = [edge["id"] for edge in self.document["road"]["edges"]]
        self.assertEqual(ids, ["in0", "out0", "in1", "out1", "in2", "out2", "in3", "out3"])
        junction = self.document["road"]["nodes"][0]
        self.assertEqual(junction["id"], "jcentre")
        # Every edge starts or ends at the junction, so the network is connected.
        for edge in self.document["road"]["edges"]:
            self.assertIn(junction["id"], (edge["from_node"], edge["to_node"]))

    def test_approach_length_is_clipped_to_the_study_area(self):
        junction = self.document["road"]["nodes"][0]["position"]
        ends = {
            edge["id"]: edge
            for edge in self.document["road"]["edges"]
            if edge["id"].startswith("out")
        }
        self.assertEqual(len(ends), 4)
        for edge in ends.values():
            end = edge["geometry"][-1]
            length = math.hypot(end["x"] - junction["x"], end["y"] - junction["y"])
            self.assertAlmostEqual(length, osm.APPROACH_M, delta=0.5)

    def test_lanes_speeds_and_access_come_from_the_tags(self):
        # Approaches are ordered by bearing: out0 north, out1 east, out2 south, out3 west.
        north = next(edge for edge in self.document["road"]["edges"] if edge["id"] == "out0")
        west = next(edge for edge in self.document["road"]["edges"] if edge["id"] == "out3")
        # Primary: 4 lanes total, 2 per direction, plus the tagged cycle lane.
        self.assertEqual([lane["use"] for lane in north["lanes"]], ["bicycle", "general", "general"])
        self.assertAlmostEqual(north["speed_limit_mps"], 30 * 0.44704, places=3)
        # Secondary: 2 lanes total, 1 per direction, no cycleway tag.
        self.assertEqual([lane["use"] for lane in west["lanes"]], ["general"])
        self.assertAlmostEqual(west["speed_limit_mps"], 25 * 0.44704, places=3)

    def test_geometry_endpoints_match_their_nodes(self):
        nodes = {node["id"]: node["position"] for node in self.document["road"]["nodes"]}
        for edge in self.document["road"]["edges"]:
            self.assertEqual(edge["geometry"][0]["x"], nodes[edge["from_node"]]["x"])
            self.assertEqual(edge["geometry"][0]["y"], nodes[edge["from_node"]]["y"])
            self.assertEqual(edge["geometry"][-1]["x"], nodes[edge["to_node"]]["x"])
            self.assertEqual(edge["geometry"][-1]["y"], nodes[edge["to_node"]]["y"])

    def test_lane_ids_are_unique_and_non_empty(self):
        for edge in self.document["road"]["edges"]:
            ids = [lane["id"] for lane in edge["lanes"]]
            self.assertEqual(len(ids), len(set(ids)))
            self.assertTrue(all(ids))

    def test_demand_references_real_edges_and_the_tagged_modes(self):
        edges = {edge["id"] for edge in self.document["road"]["edges"]}
        flows = self.document["demand"]["flows"]
        self.assertEqual(len(flows), 6)  # four approaches, one bus line, one bike flow
        for flow in flows:
            self.assertIn(flow["origin_edge"], edges)
            self.assertIn(flow["destination_edge"], edges)
            self.assertNotEqual(flow["origin_edge"], flow["destination_edge"])
            self.assertGreater(flow["count"], 0)
        self.assertEqual([flow["id"] for flow in flows], ["flow0", "flow1", "flow2", "flow3", "bus", "bikes"])
        # A primary approach carries more than a residential default.
        self.assertEqual(flows[0]["count"], 183)
        self.assertEqual(flows[1]["count"], 142)

    def test_signal_plan_targets_the_junction_node(self):
        plans = self.document["signals"]["plans"]
        self.assertEqual(len(plans), 1)
        self.assertEqual(plans[0]["node_id"], "jcentre")
        self.assertEqual([phase["name"] for phase in plans[0]["phases"]],
                         ["green 1", "clearance 1", "green 2", "clearance 2"])

    def test_unsignalised_junction_has_no_plan(self):
        nodes, ways = osm.parse_osm(four_way_extract())
        nodes["centre"]["tags"] = {}
        document, _ = osm.build_scenario(nodes, ways, "centre", LAT, LON)
        self.assertEqual(document["signals"], {"plans": []})

    def test_source_names_the_ways_and_the_attribution(self):
        self.assertEqual(self.source["provider"], "OpenStreetMap")
        self.assertEqual(self.source["license"], "ODbL-1.0")
        self.assertEqual(sorted(self.source["wayIds"]), ["east_west", "north_south"])
        self.assertIn("clipped to 140 m", self.source["note"])


class OnewayTest(unittest.TestCase):
    def test_one_way_primary_leaves_a_single_leg(self):
        nodes, ways = osm.parse_osm(four_way_extract(oneway="yes"))
        legs = osm._approach_legs(nodes, ways, "centre", LAT, LON)
        # Both directions of the secondary, plus only the permitted direction of the primary.
        self.assertEqual(len(legs), 3)
        document, _ = osm.build_scenario(nodes, ways, "centre", LAT, LON)
        primary_edges = [edge["id"] for edge in document["road"]["edges"] if edge["id"].endswith("0")]
        self.assertEqual(primary_edges, ["out0"])  # northbound only; the southbound leg is not built

    def test_a_junction_with_no_inbound_leg_is_rejected(self):
        # Three one-way ways all leaving the junction: nothing can enter the study area.
        nodes_xml = node_xml("hub", LAT, LON, {"highway": "traffic_signals"})
        ways_xml = ""
        for index in range(3):
            lat, lon = offset(LAT, LON, math.cos(index * 2.094) * 100, math.sin(index * 2.094) * 100)
            nodes_xml += node_xml("end%d" % index, lat, lon)
            ways_xml += way_xml("way%d" % index, ["hub", "end%d" % index],
                               {"highway": "residential", "oneway": "yes"})
        nodes, ways = osm.parse_osm('<osm version="0.6">%s%s</osm>' % (nodes_xml, ways_xml))
        with self.assertRaises(osm.OsmError) as caught:
            osm.build_scenario(nodes, ways, "hub", LAT, LON)
        self.assertEqual(caught.exception.code, "unusable_junction")


class SurveyStoreTest(unittest.TestCase):
    def test_scenario_for_a_stored_survey_and_unknown_ids(self):
        survey_id, junctions, fetched_at = osm.store_survey(four_way_extract(), LAT, LON, 400)
        self.assertRegex(fetched_at, r"^\d{4}-\d{2}-\d{2}T")
        self.assertEqual(len(junctions), 1)
        document, source = osm.scenario_for(survey_id, junctions[0]["id"])
        self.assertEqual(source["junctionId"], "centre")
        self.assertEqual(validate_scenario(document), [])
        with self.assertRaises(osm.OsmError) as caught:
            osm.scenario_for("missing", "centre")
        self.assertEqual(caught.exception.code, "unknown_survey")
        with self.assertRaises(osm.OsmError) as caught:
            osm.scenario_for(survey_id, "nope")
        self.assertEqual(caught.exception.code, "unknown_junction")


class FetchTest(unittest.TestCase):
    def test_fetch_extract_builds_an_osm_api_url(self):
        seen = []

        def fake_get(url, timeout=30.0):
            seen.append(url)
            return "<osm/>"

        self.assertEqual(osm.fetch_extract(LAT, LON, 400, fake_get), "<osm/>")
        self.assertIn("bbox=", seen[0])
        self.assertIn("api.openstreetmap.org/api/0.6/map", seen[0])

    def test_search_places_parses_nominatim_results(self):
        payload = '[{"display_name":"Kendall Square, Cambridge","lat":"42.36","lon":"-71.08"}]'
        results = osm.search_places("Kendall", lambda url, timeout=30.0: payload)
        self.assertEqual(results, [{"label": "Kendall Square, Cambridge", "lat": 42.36, "lon": -71.08}])

    def test_search_places_rejects_short_queries_and_bad_payloads(self):
        with self.assertRaises(osm.OsmError):
            osm.search_places("ab", lambda url, timeout=30.0: "[]")
        with self.assertRaises(osm.OsmError) as caught:
            osm.search_places("Kendall", lambda url, timeout=30.0: "not json")
        self.assertEqual(caught.exception.code, "geocoder_unavailable")

    def test_upstream_failures_become_stable_codes(self):
        def explode(url, timeout=30.0):
            raise OSError("network down")

        with self.assertRaises(osm.OsmError) as caught:
            osm.fetch_extract(LAT, LON, 400, explode)
        self.assertEqual(caught.exception.code, "osm_unavailable")
        with self.assertRaises(osm.OsmError) as caught:
            osm.search_places("Kendall", explode)
        self.assertEqual(caught.exception.code, "geocoder_unavailable")


class LocationEndpointTest(tornado.testing.AsyncHTTPTestCase):
    """The three /location endpoints with the network calls replaced by fixtures."""

    def get_app(self):
        bridge = mock.Mock()
        bridge.scenario = None
        self.bridge = bridge
        server.OSM_STATUS  # imported for its side effect of documenting the codes
        return tornado.web.Application([
            (r"/location/search", server.LocationSearchHandler, {"bridge": bridge}),
            (r"/location/survey", server.LocationSurveyHandler, {"bridge": bridge}),
            (r"/location/scenario", server.LocationScenarioHandler, {"bridge": bridge}),
        ])

    def post_json(self, path, payload):
        return self.fetch(path, method="POST", body=json.dumps(payload),
                          headers={"Content-Type": "application/json"})

    def test_search_returns_labelled_places(self):
        with mock.patch.object(osm, "search_places",
                               return_value=[{"label": "Kendall Square", "lat": 42.36, "lon": -71.08}]):
            response = self.post_json("/location/search", {"query": "Kendall"})
        self.assertEqual(response.code, 200)
        self.assertEqual(json.loads(response.body)["results"][0]["label"], "Kendall Square")

    def test_search_rejects_a_missing_query_and_upstream_failure(self):
        self.assertEqual(self.post_json("/location/search", {}).code, 400)
        with mock.patch.object(osm, "search_places",
                               side_effect=osm.OsmError("geocoder_unavailable", "down")):
            response = self.post_json("/location/search", {"query": "Kendall"})
        self.assertEqual(response.code, 503)
        self.assertEqual(json.loads(response.body)["error"]["code"], "geocoder_unavailable")

    def test_survey_stores_the_extract_and_returns_the_source(self):
        with mock.patch.object(osm, "fetch_extract", return_value="<osm/>"), \
                mock.patch.object(osm, "store_survey",
                                  return_value=("survey-1", [{"id": "centre"}], "2026-01-01T00:00:00Z")):
            response = self.post_json("/location/survey", {"lat": LAT, "lon": LON, "radius_m": 400})
        self.assertEqual(response.code, 200)
        body = json.loads(response.body)
        self.assertEqual(body["surveyId"], "survey-1")
        self.assertEqual(body["junctions"][0]["id"], "centre")
        self.assertEqual(body["source"]["license"], "ODbL-1.0")

    def test_survey_rejects_bad_coordinates(self):
        response = self.post_json("/location/survey", {"lat": 120, "lon": LON})
        self.assertEqual(response.code, 400)
        self.assertEqual(json.loads(response.body)["error"]["code"], "bad_coordinates")

    def test_scenario_returns_a_document_or_a_stable_error(self):
        document, source = osm.build_scenario(*osm.parse_osm(four_way_extract()), "centre", LAT, LON)
        with mock.patch.object(osm, "scenario_for", return_value=(document, source)):
            response = self.post_json("/location/scenario",
                                      {"surveyId": "s", "junctionId": "centre", "label": "Kendall"})
        self.assertEqual(response.code, 200)
        self.assertEqual(json.loads(response.body)["scenario"]["id"], "osm-centre")
        with mock.patch.object(osm, "scenario_for",
                               side_effect=osm.OsmError("unknown_junction", "gone")):
            response = self.post_json("/location/scenario", {"surveyId": "s", "junctionId": "x"})
        self.assertEqual(response.code, 404)


if __name__ == "__main__":
    unittest.main()
