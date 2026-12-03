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


def four_way_extract(oneway=None, primary_tags=None, extra=""):
    """A signalised cross: a 4-lane primary north-south and a 2-lane secondary east-west.

    `primary_tags` are added to the primary's tags; `extra` is appended OSM XML.
    """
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
    primary.update(primary_tags or {})
    ways = [
        way_xml("north_south", ["south_far", "south", "centre", "north", "north_far"], primary),
        way_xml("east_west", ["west_far", "west", "centre", "east", "east_far"], secondary),
    ]
    return "<osm version=\"0.6\">%s%s%s</osm>" % ("".join(nodes), "".join(ways), extra)


def square_xml(prefix, north_m, east_m, size_m, tags):
    """A closed square way (building, land use) centred at the offset, with its corner nodes."""
    half = size_m / 2.0
    corners = [(-half, -half), (-half, half), (half, half), (half, -half)]
    xml = "".join(node_xml("%s_%d" % (prefix, index), *offset(LAT, LON, north_m + dn, east_m + de))
                  for index, (dn, de) in enumerate(corners))
    refs = ["%s_%d" % (prefix, index) for index in range(4)] + ["%s_0" % prefix]
    return xml + way_xml(prefix, refs, tags)


def built_up_extract(primary_tags=None):
    """The cross inside residential land use, with 40 buildings, a bus stop and a suburb node."""
    extra = square_xml("landuse", 0, 0, 600, {"landuse": "residential"})
    for index in range(40):
        north = 40 + (index // 8) * 15
        east = -70 + (index % 8) * 20
        extra += square_xml("b%d" % index, north, east, 8, {"building": "yes"})
    extra += node_xml("stop", *offset(LAT, LON, 30, 12), {"highway": "bus_stop"})
    extra += node_xml("place", *offset(LAT, LON, 200, 200), {"place": "suburb", "name": "Kendall"})
    return four_way_extract(primary_tags=primary_tags, extra=extra)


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
        # `cycleway:right=lane` is a painted facility with no tagged buffer.
        self.assertEqual(north["lanes"][0].get("facility"), "painted")
        self.assertNotIn("buffer_width_m", north["lanes"][0])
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
        self.assertEqual(len(flows), 14)  # 4 approaches x 3 movements, one bus line, one bike flow
        for flow in flows:
            self.assertIn(flow["origin_edge"], edges)
            self.assertIn(flow["destination_edge"], edges)
            # No U-turns: the destination is always another leg.
            self.assertNotEqual(flow["origin_edge"][2:], flow["destination_edge"][3:])
            self.assertGreater(flow["count"], 0)
        self.assertEqual([flow["id"] for flow in flows[:3]], ["flow0_left", "flow0_through", "flow0_right"])
        self.assertEqual([flow["id"] for flow in flows[-2:]], ["bus", "bikes"])

    def test_turning_movements_split_each_approach_volume_by_default(self):
        flows = {flow["id"]: flow for flow in self.document["demand"]["flows"]}
        # Southbound from the north leg: left is east (out1), through south (out2), right west (out3).
        self.assertEqual([flows["flow0_%s" % turn]["destination_edge"] for turn in ("left", "through", "right")],
                         ["out1", "out2", "out3"])
        # Primary 1100 veh/h -> 183 in 600 s, split 15/60/25 by largest remainder.
        self.assertEqual([flows["flow0_%s" % turn]["count"] for turn in ("left", "through", "right")],
                         [27, 110, 46])
        # Secondary 850 veh/h -> 142.
        self.assertEqual(sum(flows["flow1_%s" % turn]["count"] for turn in ("left", "through", "right")), 142)
        # Buses go straight along the busiest (primary) corridor; bikes start on the cycleway leg.
        self.assertEqual((flows["bus"]["origin_edge"], flows["bus"]["destination_edge"]), ("in0", "out2"))
        self.assertEqual(flows["bikes"]["origin_edge"], "in0")
        self.assertIn("15/60/25% left/through/right by default", self.source["note"])
        self.assertIn("hourly volumes from road class (not counts)", self.source["note"])

    def test_turn_lanes_tag_sets_the_split(self):
        # The north leg is walked in way order, so its inbound traffic is the way's backward direction.
        nodes, ways = osm.parse_osm(four_way_extract(primary_tags={"turn:lanes:backward": "left|through"}))
        document, source = osm.build_scenario(nodes, ways, "centre", LAT, LON)
        flows = {flow["id"]: flow["count"] for flow in document["demand"]["flows"]}
        self.assertEqual((flows["flow0_left"], flows["flow0_through"]), (92, 91))
        self.assertNotIn("flow0_right", flows)
        # The south leg has no forward tag and keeps the default split.
        self.assertEqual(flows["flow2_right"], 46)
        self.assertIn("from turn:lanes where tagged, otherwise 15/60/25%", source["note"])
        self.assertEqual(validate_scenario(document), [])

    def test_apportion_sums_to_the_total(self):
        self.assertEqual(osm._apportion(10, [1, 2, 1]), [3, 5, 2])
        self.assertEqual(sum(osm._apportion(7, [1, 1, 1])), 7)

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


class ContextTest(unittest.TestCase):
    def build(self, xml):
        nodes, ways = osm.parse_osm(xml)
        features = osm.parse_features(xml, nodes)
        return osm.build_scenario(nodes, ways, "centre", LAT, LON, features=features)

    def test_missing_stays_missing(self):
        document, source = osm.build_scenario(*osm.parse_osm(four_way_extract()), "centre", LAT, LON)
        # Only the tagged 30 mph limit is known; area, sidewalks and transit are left out.
        self.assertEqual(document["context"], {"posted_speed_mps": 13.411})
        self.assertNotIn("inferred", source["note"].split("estimated:")[0].lower())

    def test_tagged_sidewalks_and_built_up_area(self):
        document, source = self.build(built_up_extract(
            {"sidewalk": "both", "sidewalk:left:width": "2.4", "sidewalk:right:width": "1.5 m"}))
        context = document["context"]
        self.assertEqual(context["area_type"], "urban_residential")  # 40 buildings within 150 m
        self.assertTrue(context["urbanized"])
        self.assertEqual(context["place_class"], "suburb")
        self.assertEqual((context["sidewalk_left"], context["sidewalk_right"]), (True, True))
        self.assertEqual((context["sidewalk_left_width_m"], context["sidewalk_right_width_m"]), (2.4, 1.5))
        self.assertTrue(context["pedestrians_legally_allowed"])
        self.assertTrue(context["transit_service"])
        # Tagged sidewalks and stops are mapped data; the area and "allowed because a sidewalk exists" are not.
        self.assertEqual(context["inferred"], ["area_type", "urbanized", "pedestrians_legally_allowed"])
        self.assertEqual(validate_scenario(document), [])
        note = source["note"]
        self.assertIn("left sidewalk, right sidewalk", note.split("estimated:")[0])
        self.assertIn("area type, urbanized status, pedestrian access", note.split("estimated:")[1])

    def test_separately_mapped_sidewalk_is_assigned_to_its_side(self):
        # The primary runs south -> north, so a footway 8 m east of it is on its right.
        extra = ""
        refs = []
        for index, north in enumerate((20, 50, 80)):
            extra += node_xml("sw%d" % index, *offset(LAT, LON, north, 8))
            refs.append("sw%d" % index)
        extra += way_xml("sidewalk", refs, {"highway": "footway", "footway": "sidewalk", "width": "1.8"})
        document, _ = self.build(four_way_extract(extra=extra))
        context = document["context"]
        self.assertEqual((context["sidewalk_right"], context["sidewalk_right_width_m"]), (True, 1.8))
        self.assertNotIn("sidewalk_left", context)
        self.assertIn("sidewalk_right", context["inferred"])

    def test_pedestrian_access_tags(self):
        self.assertEqual(osm._pedestrians({"highway": "primary", "motorroad": "yes"}, True), (False, False))
        self.assertEqual(osm._pedestrians({"highway": "primary", "foot": "yes"}, False), (True, False))
        self.assertEqual(osm._pedestrians({"highway": "motorway"}, False), (False, True))
        self.assertEqual(osm._pedestrians({"highway": "primary"}, False), (None, False))
        sides = osm._sidewalks({"sidewalk": "right"})
        self.assertEqual((sides["left"][0], sides["right"][0]), (False, True))

    def test_rural_village_and_commercial_centre(self):
        self.assertEqual(osm._area({"lat": LAT, "lon": LON}, "village", None, "primary"),
                         ("rural_village", False))
        ring = [offset(LAT, LON, n, e) for n, e in ((-50, -50), (-50, 50), (50, 50), (50, -50), (-50, -50))]
        features = {"buildings": [], "landuse": [("retail", ring)]}
        self.assertEqual(osm._area({"lat": LAT, "lon": LON}, None, features, "secondary"),
                         ("suburban_town_center", True))


class BikeFacilityTest(unittest.TestCase):
    def test_cycleway_tags_map_to_facility_classes(self):
        self.assertEqual(osm._bike_facility({"cycleway:right": "lane"}), ("painted", None))
        self.assertEqual(osm._bike_facility({"cycleway": "track"}), ("separated", None))
        self.assertEqual(osm._bike_facility({"cycleway": "separate"}), ("separated", None))
        self.assertEqual(
            osm._bike_facility({"cycleway:right": "lane", "cycleway:right:buffer": "0.6"}),
            ("buffered", 0.6))
        # A buffer wider than the bike lane is a tagging error, not a buffer.
        self.assertEqual(
            osm._bike_facility({"cycleway:right": "lane", "cycleway:buffer": "3 m"}),
            ("painted", None))
        # Nothing tagged, nothing claimed.
        self.assertEqual(osm._bike_facility({}), (None, None))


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
        survey_id, junctions, fetched_at = osm.store_survey(built_up_extract(), LAT, LON, 400)
        self.assertRegex(fetched_at, r"^\d{4}-\d{2}-\d{2}T")
        self.assertEqual(len(junctions), 1)
        document, source = osm.scenario_for(survey_id, junctions[0]["id"])
        self.assertEqual(source["junctionId"], "centre")
        self.assertEqual(validate_scenario(document), [])
        # The stored survey keeps the non-road features for the context.
        self.assertEqual(document["context"]["area_type"], "urban_residential")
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
