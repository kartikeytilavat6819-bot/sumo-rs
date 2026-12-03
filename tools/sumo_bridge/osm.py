"""Turn an OpenStreetMap extract into a study scenario the bridge can run.

The extract comes from the public OSM map API for a small bounding box, so no
Overpass instance is needed. We keep drivable ways, pick the junction the user
chose in the browser, and model each approach as its centrelines clipped to
``APPROACH_M`` metres. Lane counts, widths, speeds, one-way rules, cycle/bus
tags (including the bike facility class and a tagged buffer) and traffic
signals come from the OSM tags.

This is a simplified study network derived from real data, not a survey: the
approach geometry is the real centreline, the junction is rebuilt by netconvert
from the scenario document.

The scenario `context` (area type, sidewalks, pedestrian access, posted speed,
transit) is read from the principal way's tags and the extract around the
junction. Values that come from a heuristic are listed in `context.inferred`;
values OSM does not say anything about are left out:

- area type / urbanized: inferred from the nearest `place` node, the `landuse`
  polygon holding the junction and the buildings within BUILDING_RADIUS_M
  (see `_area`); the road class breaks the suburban tie;
- sidewalks: `sidewalk`, `sidewalk:left|right|both` (+ `:width`) on the
  principal way are mapped data; a separately drawn `footway=sidewalk` running
  alongside is assigned to a side geometrically, so that side is inferred;
- pedestrians legally allowed: `foot`, `access`, `motorroad` tags are mapped;
  "allowed because a sidewalk exists" and "not on a motorway" are inferred;
- transit service: a `route=bus` relation on an incident way or a bus stop near
  the junction (mapped); absence of both says nothing, so the field stays out.

Demand is one flow per turning movement. The split comes from `turn:lanes`
on the approach where tagged, otherwise DEFAULT_SPLIT; approach volumes are
estimated from the road class (CLASS_VOLUME), never counted.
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
#: Share of an approach's traffic per movement when `turn:lanes` is not tagged.
DEFAULT_SPLIT = {"left": 0.15, "through": 0.60, "right": 0.25}
#: A movement deflecting less than this from straight ahead is "through".
THROUGH_DEG = 45.0
#: `turn:lanes` arrows -> movement; `reverse` (U-turn) and unknown arrows are ignored.
TURN_ARROWS = {
    "left": "left", "slight_left": "left", "sharp_left": "left",
    "through": "through", "none": "through", "": "through",
    "merge_to_left": "through", "merge_to_right": "through",
    "right": "right", "slight_right": "right", "sharp_right": "right",
}
#: Buildings counted around the junction for the area-type heuristic.
BUILDING_RADIUS_M = 150.0
URBAN_BUILDINGS = 30
SUBURBAN_BUILDINGS = 8
URBAN_PLACES = {"city", "town", "suburb", "quarter", "neighbourhood", "city_block", "borough"}
RURAL_PLACES = {"village", "hamlet", "isolated_dwelling", "farm"}
URBAN_LANDUSE = {"residential", "commercial", "retail"}
ARTERIAL = {"motorway", "trunk", "primary", "secondary"}
#: Bus stops this close to the junction mean a bus service uses the corridor.
BUS_STOP_M = 100.0
FOOT_ALLOWED = ("yes", "designated", "permissive")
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

def _root(xml_text):
    try:
        return ET.fromstring(xml_text)
    except ET.ParseError as error:
        raise OsmError("bad_osm", "OpenStreetMap data is not valid XML: %s" % error)


def parse_osm(xml_text):
    """Minimal OSM XML reader: nodes with tags, drivable ways with their node ids."""
    root = _root(xml_text)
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


def parse_features(xml_text, nodes):
    """The non-road context in the same extract: buildings, land use, sidewalks, bus routes.

    `nodes` is parse_osm's node table; points are (lat, lon).
    """
    root = _root(xml_text)
    features = {"buildings": [], "landuse": [], "sidewalks": [], "bus_ways": set()}
    for way in root.findall("way"):
        tags = _tags(way)
        points = [(nodes[ref]["lat"], nodes[ref]["lon"])
                  for ref in (nd.get("ref") for nd in way.findall("nd")) if ref in nodes]
        if not points:
            continue
        if tags.get("building") not in (None, "no"):
            features["buildings"].append((sum(p[0] for p in points) / len(points),
                                          sum(p[1] for p in points) / len(points)))
        # shortcut: landuse multipolygon relations are ignored, add them if junctions read as rural in town.
        if tags.get("landuse") and len(points) >= 4 and points[0] == points[-1]:
            features["landuse"].append((tags["landuse"], points))
        if tags.get("highway") == "footway" and tags.get("footway") == "sidewalk":
            features["sidewalks"].append({"points": points, "tags": tags})
    for relation in root.findall("relation"):
        tags = _tags(relation)
        if tags.get("type") == "route" and tags.get("route") in ("bus", "trolleybus"):
            features["bus_ways"].update(member.get("ref") for member in relation.findall("member")
                                        if member.get("type") == "way")
    return features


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
                    "step": step,
                    "one_way": one_way,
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

def _maxspeed(tags):
    """The tagged speed limit in m/s, or None when `maxspeed` is absent or unreadable."""
    raw = (tags.get("maxspeed") or "").strip().lower()
    match = re.match(r"^([0-9]+(?:\.[0-9]+)?)\s*(mph|km/h|kmh|kph)?$", raw)
    if not match:
        return None
    value = float(match.group(1))
    # A bare number in OSM is km/h by convention; US tags usually say "NN mph".
    if match.group(2) == "mph":
        return max(2.0, value * 0.44704)
    return max(2.0, value / 3.6)


def _parse_speed(tags, highway):
    speed = _maxspeed(tags)
    return speed if speed is not None else CLASS_SPEED_MPS.get(highway, 11.2)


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


#: Bike lane width used when OSM does not carry one.
BIKE_LANE_WIDTH_M = 1.8


def _bike_facility(tags):
    """(facility class, buffer metres) for the bicycle lane of a way, or (None, None).

    `track` (and `separate`, a cycleway drawn as its own way along the corridor)
    is physically separated from traffic; a painted `lane` is painted unless a
    buffer width is tagged beside it. Only a tagged buffer is recorded: OSM
    saying nothing about a buffer is not a zero, and it is never invented.
    """
    facility = None
    for key in ("cycleway", "cycleway:left", "cycleway:right", "cycleway:both"):
        value = tags.get(key)
        if value in (None, "no", "none"):
            continue
        if value in ("track", "separate"):
            facility = "separated"
        elif facility is None:
            facility = "painted"
    if facility is None:
        return None, None
    buffer = _bike_buffer(tags)
    if buffer is None:
        return facility, None
    # A painted lane with a tagged buffer is a buffered lane.
    return ("buffered" if facility == "painted" else facility), buffer


def _bike_buffer(tags):
    """The tagged `cycleway*buffer` width in metres, or None when untagged or implausible.

    A buffer wider than the bike lane itself is a tagging error the bridge
    rejects, so it is left out rather than turned into an invalid scenario.
    """
    for key in ("cycleway:buffer", "cycleway:left:buffer", "cycleway:right:buffer",
                "cycleway:both:buffer"):
        width = _metres(tags.get(key))
        if width is not None:
            return width if width <= BIKE_LANE_WIDTH_M else None
    return None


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
        facility, buffer = _bike_facility(approach["tags"])
        bike = {**general, "use": "bicycle", "width_m": BIKE_LANE_WIDTH_M}
        if facility is not None:
            bike["facility"] = facility
        if buffer is not None:
            bike["buffer_width_m"] = buffer
        lanes.append(bike)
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


def build_scenario(nodes, ways, junction_id, origin_lat, origin_lon, label="", features=None):
    """A P10 scenario document for one OSM junction, or OsmError.

    `features` (from parse_features) adds buildings, land use, separate
    sidewalks and bus routes to the context; without it those stay unknown.
    """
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
    flows, split_source = _demand(inbound, outbound)
    context = _context(nodes, node, junction_id, incident, features)
    document = {
        "schema_version": 1,
        "id": "osm-%s" % safe(junction_id),
        "revision": 1,
        "name": name,
        "road": {"nodes": node_list, "edges": edges},
        "demand": {"flows": flows},
        "signals": _signals(nodes, node, incident, junction_id, junction_node, movements),
        "transit": {"stops": [], "lines": []},
        "simulation": {"begin_s": 0.0, "end_s": 600.0, "step_s": 0.1, "random_seed": 42},
    }
    if context:
        document["context"] = context
    return document, _source(junction_id, node, incident, context, split_source)


#: Context fields as the source note names them.
CONTEXT_LABELS = {
    "area_type": "area type", "urbanized": "urbanized status", "place_class": "place class",
    "sidewalk_left": "left sidewalk", "sidewalk_right": "right sidewalk",
    "sidewalk_left_width_m": "left sidewalk width", "sidewalk_right_width_m": "right sidewalk width",
    "pedestrians_legally_allowed": "pedestrian access", "posted_speed_mps": "posted speed",
    "transit_service": "transit service",
}


def _source(junction_id, node, incident, context, split_source):
    source = dict(ATTRIBUTION)
    inferred = context.get("inferred", [])
    mapped = "".join(", " + CONTEXT_LABELS[key] for key in CONTEXT_LABELS
                     if key in context and key not in inferred)
    guessed = "".join(", " + CONTEXT_LABELS[key] for key in inferred)
    source.update({
        "junctionId": junction_id,
        "lat": node["lat"],
        "lon": node["lon"],
        "wayIds": [way["id"] for way in incident],
        "note": "From OpenStreetMap: approach centrelines clipped to %d m and rebuilt by netconvert, "
                "lane counts, speeds, access and signals%s; estimated: hourly volumes from road class "
                "(not counts), turning splits %s%s."
                % (int(APPROACH_M), mapped, split_source, guessed),
    })
    return source


# -- context ----------------------------------------------------------------

def _principal_way(incident):
    """The highest-class incident way: the roadway the context describes."""
    return max(incident, key=lambda way: CLASS_VOLUME.get(way["tags"]["highway"], 0))


def _context(nodes, node, junction_id, incident, features):
    """The scenario `context` section: only what OSM supports, heuristics listed in `inferred`."""
    principal = _principal_way(incident)
    tags = principal["tags"]
    context, inferred = {}, []

    def put(key, value, guessed):
        if value is None:
            return
        context[key] = value
        if guessed:
            inferred.append(key)

    place = _nearest_place(nodes, node)
    area_type, urbanized = _area(node, place, features, tags["highway"])
    put("area_type", area_type, True)
    put("urbanized", urbanized, True)
    put("place_class", place, False)

    sides = _sidewalks(tags)
    if features and (sides["left"][0] is None or sides["right"][0] is None):
        alongside = _separate_sidewalks(nodes, principal, junction_id, features["sidewalks"])
        for side, footway in alongside.items():
            if sides[side][0] is None:
                sides[side] = (True, _metres(footway.get("width")), True)
    for side in ("left", "right"):
        present, width, guessed = sides[side]
        put("sidewalk_%s" % side, present, guessed)
        put("sidewalk_%s_width_m" % side, width if present else None, False)

    allowed, guessed = _pedestrians(tags, sides["left"][0] or sides["right"][0])
    put("pedestrians_legally_allowed", allowed, guessed)
    speed = _maxspeed(tags)
    put("posted_speed_mps",
        round(speed if speed is not None else CLASS_SPEED_MPS.get(tags["highway"], 11.2), 3),
        speed is None)
    put("transit_service", _transit(nodes, node, incident, features), False)
    if inferred:
        context["inferred"] = inferred
    return context


def _nearest_place(nodes, node):
    """The `place` value of the nearest place node in the extract, or None."""
    places = [(_distance_m(node, other), other["tags"]["place"])
              for other in nodes.values() if other["tags"].get("place")]
    return min(places)[1] if places else None


def _area(node, place, features, highway):
    """(PDDG area type, urbanized) from place, land use and buildings; (None, None) without evidence.

    Heuristic: commercial/retail land use around the junction is a town centre,
    or a CBD when dense; >= URBAN_BUILDINGS buildings within BUILDING_RADIUS_M
    is urban residential; >= SUBURBAN_BUILDINGS, residential land use or an
    urban place is suburban (high density on an arterial road class, low
    otherwise); a village/hamlet place is a rural village; anything else with
    some buildings is rural developed. With no buildings, land use or place in
    the extract OSM is silent, so nothing is inferred.
    """
    buildings = 0
    landuse = None
    if features:
        buildings = sum(1 for lat, lon in features["buildings"]
                        if _distance_m(node, {"lat": lat, "lon": lon}) <= BUILDING_RADIUS_M)
        landuse = next((value for value, ring in features["landuse"]
                        if _inside(node["lat"], node["lon"], ring)), None)
    if not buildings and landuse is None and place is None:
        return None, None
    urbanized = (buildings >= SUBURBAN_BUILDINGS or landuse in URBAN_LANDUSE
                 or place in URBAN_PLACES)
    if landuse in ("commercial", "retail"):
        area = "cbd" if buildings >= URBAN_BUILDINGS else "suburban_town_center"
    elif buildings >= URBAN_BUILDINGS:
        area = "urban_residential"
    elif buildings >= SUBURBAN_BUILDINGS or landuse == "residential" or place in URBAN_PLACES:
        area = "suburban_high_density" if highway in ARTERIAL else "suburban_low_density"
    elif place in RURAL_PLACES:
        area = "rural_village"
    else:
        area = "rural_developed"
    return area, urbanized


def _inside(lat, lon, ring):
    """Ray-casting point-in-polygon on (lat, lon) pairs; fine at study-area scale."""
    inside = False
    for (lat1, lon1), (lat2, lon2) in zip(ring, ring[1:] + ring[:1]):
        if (lat1 > lat) != (lat2 > lat):
            if lon < lon1 + (lat - lat1) * (lon2 - lon1) / (lat2 - lat1):
                inside = not inside
    return inside


def _metres(raw):
    match = re.match(r"^\s*([0-9]+(?:\.[0-9]+)?)\s*(m)?\s*$", raw or "")
    if not match:
        return None
    value = float(match.group(1))
    return round(value, 2) if 0.3 <= value <= 15.0 else None


def _sidewalks(tags):
    """{side: (present, width_m, inferred)} from the way's sidewalk tags; present None = untagged."""
    present = {"left": None, "right": None}
    guessed = False
    value = tags.get("sidewalk")
    if value in ("both", "separate"):
        present = {"left": True, "right": True}
    elif value in ("no", "none"):
        present = {"left": False, "right": False}
    elif value in ("left", "right"):
        present = {value: True, ("right" if value == "left" else "left"): False}
    elif value == "yes":
        # "yes" does not say which side; both is the common meaning, so it is a guess.
        present = {"left": True, "right": True}
        guessed = True
    sides = {}
    for side in ("left", "right"):
        side_value = tags.get("sidewalk:%s" % side, tags.get("sidewalk:both"))
        side_guessed = guessed
        if side_value in ("yes", "separate"):
            present[side], side_guessed = True, False
        elif side_value == "no":
            present[side], side_guessed = False, False
        width = _metres(tags.get("sidewalk:%s:width" % side) or tags.get("sidewalk:both:width")
                        or tags.get("sidewalk:width"))
        sides[side] = (present[side], width, side_guessed and present[side] is not None)
    return sides


def _separate_sidewalks(nodes, principal, junction_id, sidewalks):
    """{side: footway tags} for `footway=sidewalk` ways running alongside the principal way.

    Sides are relative to the way's node order. Points closer than 15 m to the
    junction along the way are skipped so the cross street's sidewalks don't count.
    """
    refs = principal["nodes"]
    index = refs.index(junction_id)
    centre = nodes[junction_id]
    before = nodes[refs[max(index - 1, 0)]]
    after = nodes[refs[min(index + 1, len(refs) - 1)]]
    ax, ay = project(before["lat"], before["lon"], centre["lat"], centre["lon"])
    bx, by = project(after["lat"], after["lon"], centre["lat"], centre["lon"])
    dx, dy = bx - ax, by - ay
    length = math.hypot(dx, dy)
    found = {}
    if length == 0:
        return found
    for sidewalk in sidewalks:
        for lat, lon in sidewalk["points"]:
            x, y = project(lat, lon, centre["lat"], centre["lon"])
            along = (x * dx + y * dy) / length
            across = (dx * y - dy * x) / length  # positive: left of the way direction
            if 15.0 <= abs(along) <= 60.0 and 2.0 <= abs(across) <= 20.0:
                found.setdefault("left" if across > 0 else "right", sidewalk["tags"])
    return found


def _pedestrians(tags, sidewalk):
    """(pedestrians legally allowed, inferred?) from access tags, then sidewalk presence."""
    foot = tags.get("foot")
    if foot == "no" or tags.get("motorroad") == "yes":
        return False, False
    if foot in FOOT_ALLOWED:
        return True, False
    if tags.get("access") in ("no", "private"):
        return False, False
    if tags["highway"] in ("motorway", "motorway_link"):
        return False, True
    if sidewalk:
        return True, True
    return None, False


def _transit(nodes, node, incident, features):
    """True when a bus route uses an incident way or a bus stop is near; None when OSM is silent."""
    if features and any(way["id"] in features["bus_ways"] for way in incident):
        return True
    for other in nodes.values():
        tags = other["tags"]
        stop = tags.get("highway") == "bus_stop" or (
            tags.get("public_transport") in ("platform", "stop_position") and tags.get("bus") == "yes")
        if stop and _distance_m(node, other) <= BUS_STOP_M:
            return True
    return None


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


def _turn(inbound_leg, outbound_leg):
    """left / through / right for traffic entering on one leg and leaving on another."""
    heading = (inbound_leg["bearing"] + 180.0) % 360.0
    angle = (outbound_leg["bearing"] - heading + 540.0) % 360.0 - 180.0
    if abs(angle) < THROUGH_DEG:
        return "through"
    return "left" if angle < 0 else "right"


def _tagged_split(leg):
    """Movement shares from `turn:lanes` (or `turn`) for traffic entering on this leg, or None."""
    tags = leg["tags"]
    if leg["one_way"]:
        keys = ("turn:lanes", "turn")
    else:
        # Inbound traffic runs against the outward walk: walking +1 means arriving backward.
        direction = "backward" if leg["step"] > 0 else "forward"
        keys = ("turn:lanes:%s" % direction, "turn:%s" % direction)
    raw = next((tags[key] for key in keys if key in tags), None)
    if raw is None:
        return None
    shares = {}
    for lane in raw.split("|"):
        movements = [TURN_ARROWS[arrow.strip()] for arrow in lane.split(";")
                     if arrow.strip() in TURN_ARROWS]
        for movement in movements:
            shares[movement] = shares.get(movement, 0.0) + 1.0 / len(movements)
    return shares or None


def _apportion(total, weights):
    """Integer counts proportional to `weights` that sum to `total` (largest remainder)."""
    scale = sum(weights)
    raw = [total * weight / scale for weight in weights]
    counts = [int(value) for value in raw]
    order = sorted(range(len(raw)), key=lambda k: (-(raw[k] - counts[k]), k))
    for k in order[:total - sum(counts)]:
        counts[k] += 1
    return counts


def _movements(movement, outbound):
    """([(turn, destination, weight)], split came from tags?) for one approach; no U-turns."""
    leg = movement["leg"]
    order = ("left", "through", "right")
    targets = sorted(((_turn(leg, other["leg"]), other) for other in outbound if other["leg"] is not leg),
                     key=lambda item: order.index(item[0]))
    available = {turn for turn, _ in targets}
    tagged = _tagged_split(leg) or {}
    shares = {turn: share for turn, share in tagged.items() if turn in available}
    from_tags = sum(shares.values()) > 0
    if not from_tags:
        shares = {turn: share for turn, share in DEFAULT_SPLIT.items() if turn in available}
    per_turn = {turn: sum(1 for other, _ in targets if other == turn) for turn in available}
    weighted = [(turn, other, shares.get(turn, 0.0) / per_turn[turn]) for turn, other in targets]
    return [item for item in weighted if item[2] > 0], from_tags


def _demand(inbound, outbound):
    """One flow per turning movement, plus a bus and a bicycle flow.

    Returns (flows, how the turning split was chosen). Each approach's hourly
    volume is estimated from its road class; its movement counts add up to that
    volume over the 600 s run.
    """
    flows = []
    tagged_any = default_any = False
    approaches = []
    for position, movement in enumerate(inbound):
        targets, from_tags = _movements(movement, outbound)
        if not targets:
            continue
        tagged_any, default_any = tagged_any or from_tags, default_any or not from_tags
        volume = CLASS_VOLUME.get(movement["leg"]["highway"], 300)
        total = max(1, round(volume * 600.0 / 3600.0))
        counts = _apportion(total, [weight for _, _, weight in targets])
        seen = {}
        for (turn, destination, _), count in zip(targets, counts):
            seen[turn] = seen.get(turn, 0) + 1
            if count == 0:
                continue
            repeats = sum(1 for other, _, _ in targets if other == turn) > 1
            flows.append({
                "id": "flow%d_%s%s" % (position, turn, seen[turn] if repeats else ""),
                "origin_edge": movement["inbound"],
                "destination_edge": destination["outbound"],
                "vehicle_type": "passenger",
                "count": count,
                "start_s": 0.0,
                "interval_s": round(600.0 / count, 3),
            })
        approaches.append((volume, movement, targets))
    if not flows:
        raise OsmError("unusable_junction", "no approach can reach another leg of the junction")

    def straight_on(targets):
        """The through destination, else the busiest other leg."""
        for turn, destination, _ in targets:
            if turn == "through":
                return destination
        return max(targets, key=lambda item: CLASS_VOLUME.get(item[1]["leg"]["highway"], 0))[1]

    # Buses run straight along the busiest corridor (the first busiest approach on ties).
    _, movement, targets = max(approaches, key=lambda item: item[0])
    flows.append({
        "id": "bus",
        "origin_edge": movement["inbound"],
        "destination_edge": straight_on(targets)["outbound"],
        "vehicle_type": "bus",
        "count": 5,
        "start_s": 0.0,
        "interval_s": 120.0,
    })
    cycled = [item for item in approaches if _has_cycleway(item[1]["leg"]["tags"])]
    if cycled:
        _, movement, targets = cycled[0]
        flows.append({
            "id": "bikes",
            "origin_edge": movement["inbound"],
            "destination_edge": straight_on(targets)["outbound"],
            "vehicle_type": "bicycle",
            "count": 10,
            "start_s": 0.0,
            "interval_s": 60.0,
        })
    default_text = "%d/%d/%d%% left/through/right by default" % tuple(
        round(DEFAULT_SPLIT[turn] * 100) for turn in ("left", "through", "right"))
    if tagged_any:
        split = "from turn:lanes" + (" where tagged, otherwise " + default_text if default_any else "")
    else:
        split = default_text
    return flows, split


# -- surveys handed out to the browser --------------------------------------

SURVEYS = {}
MAX_SURVEYS = 8


def store_survey(document_text, lat, lon, radius_m):
    """Parse an extract once and keep it for the scenario request.

    Returns (survey id, junction list, fetch timestamp).
    """
    nodes, ways = parse_osm(document_text)
    features = parse_features(document_text, nodes)
    survey_id = uuid.uuid4().hex
    fetched_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    SURVEYS[survey_id] = {
        "nodes": nodes,
        "ways": ways,
        "features": features,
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
        record["lat"], record["lon"], label, record["features"],
    )
    extra["fetchedAt"] = record["fetchedAt"]
    return document, extra
