"""Turn an OpenStreetMap extract into a study scenario the bridge can run.

The extract comes from the public OSM map API for a small bounding box, so no
Overpass instance is needed. We keep drivable ways, pick the junction the user
chose in the browser, and model each approach as its centrelines clipped to
``APPROACH_M`` metres. Lane counts, widths, speeds, one-way rules, cycle/bus
tags and traffic signals come from the OSM tags.

This is a simplified study network derived from real data, not a survey: the
approach geometry is the real centreline, the junction is rebuilt by netconvert
from the scenario document.
"""
import json
import math
import re
import urllib.error
import urllib.parse
import urllib.request
import uuid
import xml.etree.ElementTree as ET
from datetime import datetime, timezone

USER_AGENT = "sumo-lab/0.1 (traffic study tool; https://github.com/kartikeytilavat6819-bot/sumo-rs)"
OSM_MAP_URL = "https://api.openstreetmap.org/api/0.6/map"
GEOCODER_URL = "https://nominatim.openstreetmap.org/search"
ATTRIBUTION = {
    "provider": "OpenStreetMap",
    "license": "ODbL-1.0",
    "url": "https://www.openstreetmap.org/copyright",
}

#: Ways a car can use. Footways, cycleways and tracks are not part of a road study.
DRIVABLE = {
    "motorway", "motorway_link", "trunk", "trunk_link", "primary", "primary_link",
    "secondary", "secondary_link", "tertiary", "tertiary_link", "unclassified",
    "residential", "living_street",
}
#: Typical urban hourly volume per approach, used only when OSM has no count data.
CLASS_VOLUME = {
    "motorway": 1800, "trunk": 1500, "primary": 1100, "secondary": 850,
    "tertiary": 600, "unclassified": 450, "residential": 300, "living_street": 150,
}
CLASS_SPEED_MPS = {
    "motorway": 29.1, "trunk": 24.6, "primary": 13.4, "secondary": 13.4,
    "tertiary": 12.5, "unclassified": 11.2, "residential": 8.9, "living_street": 6.7,
}
CLASS_LANES = {
    "motorway": 3, "trunk": 3, "primary": 2, "secondary": 2, "tertiary": 2,
    "unclassified": 2, "residential": 1, "living_street": 1,
}

#: How much of each approach is modelled; long enough to queue, short enough to compile.
APPROACH_M = 140.0
#: Two approaches closer than this bearing are the same leg (dual carriageways).
SAME_LEG_DEG = 22.0
MAX_APPROACHES = 6
MAX_CANDIDATES = 20
#: Metres per degree of latitude (close enough over a study area).
M_PER_DEG = 111_320.0
#: Longest node chain walked from a junction while looking for an approach.
WALK_M = 400.0

ONEWAY_FORWARD = ("yes", "true", "1")


class OsmError(RuntimeError):
    """A location request the bridge cannot satisfy; `code` is stable for the browser."""

    def __init__(self, code, message):
        super().__init__(message)
        self.code = code
        self.message = message


# -- fetching ---------------------------------------------------------------

def _get(url, timeout=30.0):
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(request, timeout=timeout) as response:
        return response.read().decode("utf-8", "replace")


def _is_urlerror(error):
    return isinstance(error, (urllib.error.URLError, OSError, ValueError))


def bbox_for(lat, lon, radius_m):
    """(left, bottom, right, top) around a point, never larger than the API allows."""
    radius = max(50.0, min(float(radius_m), 800.0))
    dlat = radius / M_PER_DEG
    dlon = radius / (M_PER_DEG * max(0.1, math.cos(math.radians(lat))))
    return (lon - dlon, lat - dlat, lon + dlon, lat + dlat)


def fetch_extract(lat, lon, radius_m, get=_get):
    """The OSM XML for the study area around (lat, lon). Raises OsmError."""
    left, bottom, right, top = bbox_for(lat, lon, radius_m)
    query = urllib.parse.urlencode({"bbox": "%.6f,%.6f,%.6f,%.6f" % (left, bottom, right, top)})
    try:
        return get("%s?%s" % (OSM_MAP_URL, query))
    except Exception as error:  # urllib raises a family of errors
        if _is_urlerror(error):
            raise OsmError("osm_unavailable", "OpenStreetMap could not be reached: %s" % error)
        raise


def search_places(query, get=_get):
    """Place suggestions from Nominatim, as the panel lists them."""
    text = (query or "").strip()
    if len(text) < 3:
        raise OsmError("bad_query", "type at least 3 characters")
    params = urllib.parse.urlencode({"q": text, "format": "jsonv2", "limit": 5})
    try:
        payload = get("%s?%s" % (GEOCODER_URL, params))
    except Exception as error:
        if _is_urlerror(error):
            raise OsmError("geocoder_unavailable", "The place search is unavailable: %s" % error)
        raise
    try:
        records = json.loads(payload)
    except ValueError:
        raise OsmError("geocoder_unavailable", "The place search returned no JSON")
    results = []
    for record in records if isinstance(records, list) else []:
        try:
            lat = float(record["lat"])
            lon = float(record["lon"])
        except (KeyError, TypeError, ValueError):
            continue
        label = record.get("display_name") or record.get("name") or ""
        if label:
            results.append({"label": label, "lat": lat, "lon": lon})
    return results


# -- parsing ----------------------------------------------------------------

def parse_osm(xml_text):
    """Minimal OSM XML reader: nodes with tags, drivable ways with their node ids."""
    try:
        root = ET.fromstring(xml_text)
    except ET.ParseError as error:
        raise OsmError("bad_osm", "OpenStreetMap data is not valid XML: %s" % error)
    nodes = {}
    for node in root.findall("node"):
        try:
            nodes[node.get("id")] = {
                "lat": float(node.get("lat")),
                "lon": float(node.get("lon")),
                "tags": _tags(node),
            }
        except (TypeError, ValueError):
            continue
    ways = []
    for way in root.findall("way"):
        tags = _tags(way)
        if tags.get("highway") not in DRIVABLE:
            continue
        refs = [nd.get("ref") for nd in way.findall("nd") if nd.get("ref") in nodes]
        if len(refs) >= 2:
            ways.append({"id": way.get("id"), "nodes": refs, "tags": tags})
    return nodes, ways


def _tags(element):
    tags = {}
    for tag in element.findall("tag"):
        key, value = tag.get("k"), tag.get("v")
        if key and value is not None:
            tags[key] = value
    return tags


def project(lat, lon, origin_lat, origin_lon):
    """Local metres: x east, y north, origin at the study centre."""
    x = (lon - origin_lon) * M_PER_DEG * math.cos(math.radians(origin_lat))
    y = (lat - origin_lat) * M_PER_DEG
    return x, y


def _bearing(from_lat, from_lon, to_lat, to_lon):
    north = (to_lat - from_lat) * M_PER_DEG
    east = (to_lon - from_lon) * M_PER_DEG * math.cos(math.radians(from_lat))
    return (math.degrees(math.atan2(east, north)) + 360.0) % 360.0


def _angle_gap(left, right):
    gap = abs(left - right) % 360.0
    return min(gap, 360.0 - gap)


def _distance_m(left, right):
    return math.hypot(
        (left["lat"] - right["lat"]) * M_PER_DEG,
        (left["lon"] - right["lon"]) * M_PER_DEG * math.cos(math.radians(left["lat"])),
    )


# -- junction survey --------------------------------------------------------

def _walk(nodes, refs, index, step):
    """Node ids from the junction outward, until the way ends or WALK_M is used."""
    path = [refs[index]]
    cursor = index + step
    travelled = 0.0
    previous = nodes[path[0]]
    while 0 <= cursor < len(refs) and refs[cursor] != refs[index]:
        node = nodes[refs[cursor]]
        travelled += _distance_m(previous, node)
        path.append(refs[cursor])
        previous = node
        if travelled > WALK_M:
            break
        cursor += step
    return path


def _approach_legs(nodes, incident, junction_id, origin_lat, origin_lon):
    """One entry per distinct approach: outward path, one-way flags, tags."""
    junction = nodes[junction_id]
    found = []
    for way in incident:
        refs = way["nodes"]
        tags = way["tags"]
        oneway = tags.get("oneway", "")
        for index, ref in enumerate(refs):
            if ref != junction_id:
                continue
            for step in (1, -1):
                if oneway in ONEWAY_FORWARD and step < 0:
                    continue  # traffic only runs with increasing node order
                if oneway == "-1" and step > 0:
                    continue
                path = _walk(nodes, refs, index, step)
                if len(path) < 2:
                    continue
                first = nodes[path[1]]
                bearing = _bearing(junction["lat"], junction["lon"], first["lat"], first["lon"])
                if any(_angle_gap(bearing, other["bearing"]) < SAME_LEG_DEG for other in found):
                    continue
                if len(found) >= MAX_APPROACHES:
                    continue
                projected = [project(nodes[node_id]["lat"], nodes[node_id]["lon"], origin_lat, origin_lon)
                             for node_id in path]
                if oneway in ONEWAY_FORWARD:
                    inbound, outbound = step < 0, step > 0
                elif oneway == "-1":
                    inbound, outbound = step > 0, step < 0
                else:
                    inbound = outbound = True
                one_way = oneway in ONEWAY_FORWARD or oneway == "-1"
                found.append({
                    "bearing": bearing,
                    "path": projected,
                    "end": projected[-1],
                    "tags": tags,
                    "name": tags.get("name", ""),
                    "highway": tags["highway"],
                    "speed": _parse_speed(tags, tags["highway"]),
                    "lanes": _lane_count(tags, tags["highway"], one_way),
                    "inbound": inbound,
                    "outbound": outbound,
                })
    found.sort(key=lambda approach: approach["bearing"])
    return found


def survey(nodes, ways, lat, lon, radius_m):
    """Candidate junctions, nearest first, each with its approach count."""
    by_node = {}
    for way in ways:
        for ref in set(way["nodes"]):
            by_node.setdefault(ref, []).append(way)
    candidates = []
    for node_id, incident in by_node.items():
        node = nodes.get(node_id)
        if node is None or len(incident) < 2:
            continue
        legs = _approach_legs(nodes, incident, node_id, lat, lon)
        if len(legs) < 3:
            continue
        distance = _distance_m({"lat": lat, "lon": lon}, node)
        if distance > max(radius_m, 80.0) * 1.5:
            continue
        candidates.append({
            "id": node_id,
            "lat": node["lat"],
            "lon": node["lon"],
            "name": _junction_name(node_id, incident),
            "approaches": len(legs),
            "classes": sorted({way["tags"]["highway"] for way in incident}),
            "distanceM": round(distance, 1),
            "signals": _is_signal(node, incident, nodes),
        })
    candidates.sort(key=lambda item: (item["distanceM"], item["id"]))
    return candidates[:MAX_CANDIDATES]


def _junction_name(node_id, incident):
    names = []
    for way in incident:
        name = way["tags"].get("name")
        if name and name not in names:
            names.append(name)
    if len(names) >= 2:
        return " / ".join(names[:2])
    if names:
        return names[0]
    return "Junction %s" % (node_id or "?")


def _is_signal(node, incident, nodes):
    """True when the junction is signalised.

    Mappers usually tag the signal on the approach a few metres before the
    junction, not on the shared junction node, so look nearby as well.
    """
    if node["tags"].get("highway") == "traffic_signals":
        return True
    if node["tags"].get("junction") == "traffic_signals":
        return True
    for way in incident:
        for ref in way["nodes"]:
            other = nodes.get(ref)
            if other is None or other["tags"].get("highway") != "traffic_signals":
                continue
            if _distance_m(node, other) <= 40.0:
                return True
    return False


# -- scenario ---------------------------------------------------------------

def _parse_speed(tags, highway):
    raw = (tags.get("maxspeed") or "").strip().lower()
    match = re.match(r"^([0-9]+(?:\.[0-9]+)?)\s*(mph|km/h|kmh|kph)?$", raw)
    if match:
        value = float(match.group(1))
        # A bare number in OSM is km/h by convention; US tags usually say "NN mph".
        if match.group(2) == "mph":
            return max(2.0, value * 0.44704)
        return max(2.0, value / 3.6)
    return CLASS_SPEED_MPS.get(highway, 11.2)


def _lane_count(tags, highway, one_way):
    try:
        total = int(float(tags.get("lanes", "")))
    except ValueError:
        total = CLASS_LANES.get(highway, 1)
    total = max(1, min(total, 8))
    if one_way:
        return min(total, 4)
    return max(1, min(total // 2 if total >= 2 else 1, 4))


def _has_cycleway(tags):
    keys = ("cycleway", "cycleway:left", "cycleway:right", "cycleway:both")
    return any(tags.get(key) not in (None, "no", "none", "separate") for key in keys)


def _has_busway(tags):
    keys = ("busway", "busway:left", "busway:right", "busway:both", "lanes:bus", "lanes:psv")
    return any(tags.get(key) not in (None, "no", "none") for key in keys)


def _width(tags):
    try:
        width = float(tags.get("width", ""))
        if 2.0 <= width <= 6.0:
            return round(width, 2)
    except ValueError:
        pass
    return 3.5


def _lanes(approach):
    general = {"id": "", "use": "general", "direction": "forward", "width_m": _width(approach["tags"])}
    lanes = []
    if _has_cycleway(approach["tags"]):
        lanes.append({**general, "use": "bicycle", "width_m": 1.8})
    if _has_busway(approach["tags"]):
        lanes.append({**general, "use": "bus", "width_m": 3.3})
    for _ in range(approach["lanes"]):
        lanes.append(dict(general))
    return lanes


def _lane_ids(lanes, edge_id):
    """Lane ids are unique per edge: the standards adapter rejects empty ones."""
    return [{**lane, "id": "%s_%d" % (edge_id, index)} for index, lane in enumerate(lanes)]


def _clip(points, limit):
    """Keep the part of an outward path within `limit` metres of the junction."""
    kept = [points[0]]
    total = 0.0
    for previous, point in zip(points, points[1:]):
        segment = math.hypot(point[0] - previous[0], point[1] - previous[1])
        if total + segment > limit:
            if segment > 0:
                ratio = (limit - total) / segment
                kept.append((previous[0] + (point[0] - previous[0]) * ratio,
                             previous[1] + (point[1] - previous[1]) * ratio))
            return kept
        kept.append(point)
        total += segment
    return kept


def build_scenario(nodes, ways, junction_id, origin_lat, origin_lon, label=""):
    """A P10 scenario document for one OSM junction, or OsmError."""
    node = nodes.get(junction_id)
    if node is None:
        raise OsmError("unknown_junction", "junction %s is not in this extract" % junction_id)
    incident = [way for way in ways if junction_id in way["nodes"]]
    if not incident:
        raise OsmError("unknown_junction", "junction %s has no drivable way" % junction_id)

    centre = project(node["lat"], node["lon"], origin_lat, origin_lon)
    legs = _approach_legs(nodes, incident, junction_id, origin_lat, origin_lon)
    if len(legs) < 3:
        raise OsmError("too_few_approaches",
                       "junction %s has %d approach(es); a study needs at least 3"
                       % (junction_id, len(legs)))

    def safe(name):
        return re.sub(r"[^A-Za-z0-9_.:-]", "_", str(name))

    junction_node = safe("j%s" % junction_id)
    node_list = [{"id": junction_node,
                  "position": {"x": round(centre[0], 3), "y": round(centre[1], 3), "z": 0.0}}]
    edges = []
    movements = []
    for index, leg in enumerate(legs):
        end_id = safe("a%d" % index)
        # The node sits where the modelled approach ends, so the edge geometry and
        # the node position agree exactly (the bridge and standards adapters check it).
        outward_points = _clip(leg["path"], APPROACH_M)
        end = outward_points[-1]
        node_list.append({"id": end_id, "position": {"x": round(end[0], 3), "y": round(end[1], 3), "z": 0.0}})
        outward = [{"x": round(point[0], 3), "y": round(point[1], 3), "z": 0.0}
                   for point in outward_points]
        template = _lanes(leg)
        inbound_edge = outbound_edge = None
        if leg["inbound"]:
            inbound_edge = safe("in%d" % index)
            edges.append({
                "id": inbound_edge, "from_node": end_id, "to_node": junction_node,
                "geometry": list(reversed(outward)),
                "speed_limit_mps": round(leg["speed"], 3),
                "lanes": _lane_ids(template, inbound_edge),
            })
        if leg["outbound"]:
            outbound_edge = safe("out%d" % index)
            edges.append({
                "id": outbound_edge, "from_node": junction_node, "to_node": end_id,
                "geometry": outward,
                "speed_limit_mps": round(leg["speed"], 3),
                "lanes": _lane_ids(template, outbound_edge),
            })
        movements.append({"leg": leg, "inbound": inbound_edge, "outbound": outbound_edge})

    inbound = [movement for movement in movements if movement["inbound"]]
    outbound = [movement for movement in movements if movement["outbound"]]
    if not inbound or not outbound:
        raise OsmError("unusable_junction",
                       "junction %s has no through movement: every approach is one-way outwards"
                       % junction_id)

    name = label.strip() or _junction_name(junction_id, incident)
    document = {
        "schema_version": 1,
        "id": "osm-%s" % safe(junction_id),
        "revision": 1,
        "name": name,
        "road": {"nodes": node_list, "edges": edges},
        "demand": {"flows": _demand(inbound, outbound)},
        "signals": _signals(nodes, node, incident, junction_id, junction_node, movements),
        "transit": {"stops": [], "lines": []},
        "simulation": {"begin_s": 0.0, "end_s": 600.0, "step_s": 0.1, "random_seed": 42},
    }
    return document, _source(junction_id, node, incident)


def _source(junction_id, node, incident):
    source = dict(ATTRIBUTION)
    source.update({
        "junctionId": junction_id,
        "lat": node["lat"],
        "lon": node["lon"],
        "wayIds": [way["id"] for way in incident],
        "note": "Approach centrelines from OpenStreetMap, clipped to %d m and rebuilt by netconvert; "
                "lane counts, speeds and access from OSM tags; demand from road class, not counts."
                % int(APPROACH_M),
    })
    return source


def _signals(nodes, node, incident, junction_id, junction_node, movements):
    if not _is_signal(node, incident, nodes):
        return {"plans": []}
    # Opposite legs get green together, separated by a clearance interval. The
    # bridge compiles the node into a netconvert TLS; timings are a starting point.
    first = [movement for index, movement in enumerate(movements) if index % 2 == 0]
    second = [movement for index, movement in enumerate(movements) if index % 2 == 1]
    phases = []
    for position, group in enumerate((first, second), start=1):
        phases.append({"name": "green %d" % position, "duration_s": 24.0, "movements": []})
        phases.append({"name": "clearance %d" % position, "duration_s": 3.0, "movements": []})
    return {"plans": [{
        "id": "osm-signal-%s" % re.sub(r"[^A-Za-z0-9_-]", "", str(junction_id)),
        "node_id": junction_node,
        "offset_s": 0.0,
        "phases": phases,
    }]}


def _demand(inbound, outbound):
    """Hourly volumes by road class; each inbound edge feeds another leg's outbound edge."""
    flows = []
    for position, movement in enumerate(inbound):
        leg = movement["leg"]
        volume = CLASS_VOLUME.get(leg["highway"], 300)
        # Turn through the junction onto the opposite leg where there is one.
        destination = outbound[(position + 1) % len(outbound)]
        if len(outbound) > 1:
            destination = outbound[(position + (len(outbound) // 2)) % len(outbound)]
        count = max(1, round(volume * 600.0 / 3600.0))
        flows.append({
            "id": "flow%d" % position,
            "origin_edge": movement["inbound"],
            "destination_edge": destination["outbound"],
            "vehicle_type": "passenger",
            "count": count,
            "start_s": 0.0,
            "interval_s": round(600.0 / count, 3),
        })
    if inbound:
        flows.append({
            "id": "bus",
            "origin_edge": inbound[0]["inbound"],
            "destination_edge": outbound[-1]["outbound"],
            "vehicle_type": "bus",
            "count": 5,
            "start_s": 0.0,
            "interval_s": 120.0,
        })
    if any(_has_cycleway(movement["leg"]["tags"]) for movement in inbound):
        flows.append({
            "id": "bikes",
            "origin_edge": inbound[-1]["inbound"],
            "destination_edge": outbound[0]["outbound"],
            "vehicle_type": "bicycle",
            "count": 10,
            "start_s": 0.0,
            "interval_s": 60.0,
        })
    return flows


# -- surveys handed out to the browser --------------------------------------

SURVEYS = {}
MAX_SURVEYS = 8


def store_survey(document_text, lat, lon, radius_m):
    """Parse an extract once and keep it for the scenario request.

    Returns (survey id, junction list, fetch timestamp).
    """
    nodes, ways = parse_osm(document_text)
    survey_id = uuid.uuid4().hex
    fetched_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    SURVEYS[survey_id] = {
        "nodes": nodes,
        "ways": ways,
        "lat": lat,
        "lon": lon,
        "radius_m": radius_m,
        "fetchedAt": fetched_at,
    }
    while len(SURVEYS) > MAX_SURVEYS:
        SURVEYS.pop(next(iter(SURVEYS)))
    return survey_id, survey(nodes, ways, lat, lon, radius_m), fetched_at


def scenario_for(survey_id, junction_id, label=""):
    record = SURVEYS.get(survey_id)
    if record is None:
        raise OsmError("unknown_survey", "this survey expired; search the area again")
    document, extra = build_scenario(
        record["nodes"], record["ways"], junction_id,
        record["lat"], record["lon"], label,
    )
    extra["fetchedAt"] = record["fetchedAt"]
    return document, extra
