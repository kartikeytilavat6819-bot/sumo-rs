/**
 * Minimal SUMO `net.xml` scene reader for the browser viewport.
 *
 * Only the fields the 3D view needs are read: lane shapes, widths and
 * permissions, edge functions, junction positions/shapes and the signal
 * connections that map a traffic-light state character to a lane.
 * Traffic-light *states* come from the snapshot stream, not from `net.xml`, so
 * `<tlLogic>` is ignored.
 *
 * SUMO network coordinates use metres with y growing north; Three.js uses
 * x/z with z growing south, so `y` maps to `-z`.
 */

export interface ScenePoint {
  x: number;
  y: number;
}

export interface SceneLane {
  id: string;
  edgeId: string;
  widthM: number;
  speedMps: number | null;
  shape: ScenePoint[];
  /** SUMO lane index; 0 is the rightmost lane. */
  index: number;
  /** Edge `function` attribute: '' for normal edges, else internal/crossing/walkingarea. */
  edgeFunction: string;
  /** Raw `allow` attribute ('' when absent: all classes allowed). */
  allow: string;
}

export interface SceneJunction {
  id: string;
  x: number;
  y: number;
  type: string;
  /** Junction outline polygon; empty when the network has none. */
  shape: ScenePoint[];
}

/** A signal-controlled connection: `tlId`'s state[linkIndex] governs `fromLaneId`. */
export interface SceneSignalLink {
  tlId: string;
  linkIndex: number;
  fromLaneId: string;
}

export interface NetworkScene {
  lanes: SceneLane[];
  junctions: SceneJunction[];
  signalLinks: SceneSignalLink[];
  bounds: { minX: number; minY: number; maxX: number; maxY: number };
}

const DEFAULT_LANE_WIDTH_M = 3.2;
const ATTRIBUTE = /([\w:-]+)\s*=\s*"([^"]*)"/g;

function parseAttributes(source: string): Record<string, string> {
  const attributes: Record<string, string> = {};
  ATTRIBUTE.lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = ATTRIBUTE.exec(source)) !== null) {
    attributes[match[1]] = match[2];
  }
  return attributes;
}

function parseShape(value: string | undefined): ScenePoint[] {
  if (!value) return [];
  const points: ScenePoint[] = [];
  for (const pair of value.trim().split(/\s+/)) {
    const [x, y] = pair.split(',');
    if (x === undefined || y === undefined) continue;
    const point = { x: Number(x), y: Number(y) };
    if (Number.isFinite(point.x) && Number.isFinite(point.y)) points.push(point);
  }
  return points;
}

function finiteNumber(value: string | undefined): number | null {
  if (value === undefined) return null;
  const parsed = Number(value);
  return Number.isFinite(parsed) ? parsed : null;
}

/**
 * Parse the scene subset of a SUMO network document. Throws when the payload
 * is not a `<net>` document so the UI can report a malformed scene frame
 * instead of rendering an empty viewport.
 */
export function parseNetXml(xml: string): NetworkScene {
  if (!/<\s*net\b/i.test(xml)) {
    throw new Error('Scene payload is not a SUMO network: missing <net> element');
  }

  const lanes: SceneLane[] = [];
  const edges = /<edge\b([^>]*?)>([\s\S]*?)<\/edge>/gi;
  let edgeMatch: RegExpExecArray | null;
  while ((edgeMatch = edges.exec(xml)) !== null) {
    const edge = parseAttributes(edgeMatch[1]);
    const edgeId = edge.id ?? '';
    const edgeFunction = edge.function ?? '';
    const lanesInEdge = /<lane\b([^>]*?)\/?>/gi;
    let laneMatch: RegExpExecArray | null;
    while ((laneMatch = lanesInEdge.exec(edgeMatch[2])) !== null) {
      const lane = parseAttributes(laneMatch[1]);
      const shape = parseShape(lane.shape);
      if (!lane.id || shape.length < 2) continue;
      const width = finiteNumber(lane.width);
      const speed = finiteNumber(lane.speed);
      lanes.push({
        id: lane.id,
        edgeId,
        widthM: width !== null && width > 0 ? width : DEFAULT_LANE_WIDTH_M,
        speedMps: speed !== null && speed > 0 ? speed : null,
        shape,
        index: finiteNumber(lane.index) ?? 0,
        edgeFunction,
        allow: lane.allow ?? '',
      });
    }
  }

  const junctions: SceneJunction[] = [];
  const junctionTags = /<junction\b([^>]*?)\/?>/gi;
  let junctionMatch: RegExpExecArray | null;
  while ((junctionMatch = junctionTags.exec(xml)) !== null) {
    const junction = parseAttributes(junctionMatch[1]);
    const x = finiteNumber(junction.x);
    const y = finiteNumber(junction.y);
    if (!junction.id || x === null || y === null) continue;
    junctions.push({ id: junction.id, x, y, type: junction.type ?? '', shape: parseShape(junction.shape) });
  }

  const signalLinks: SceneSignalLink[] = [];
  const connectionTags = /<connection\b([^>]*?)\/?>/gi;
  let connectionMatch: RegExpExecArray | null;
  while ((connectionMatch = connectionTags.exec(xml)) !== null) {
    const connection = parseAttributes(connectionMatch[1]);
    const linkIndex = finiteNumber(connection.linkIndex);
    if (!connection.tl || linkIndex === null || !connection.from || connection.fromLane === undefined) continue;
    signalLinks.push({ tlId: connection.tl, linkIndex, fromLaneId: `${connection.from}_${connection.fromLane}` });
  }

  if (lanes.length === 0) {
    throw new Error('Scene payload contains no <lane> shapes');
  }

  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  const include = (point: ScenePoint) => {
    minX = Math.min(minX, point.x);
    minY = Math.min(minY, point.y);
    maxX = Math.max(maxX, point.x);
    maxY = Math.max(maxY, point.y);
  };
  for (const lane of lanes) lane.shape.forEach(include);
  for (const junction of junctions) include(junction);

  return { lanes, junctions, signalLinks, bounds: { minX, minY, maxX, maxY } };
}

/** One flat, renderable piece of a lane. */
export interface LaneSegment {
  x: number;
  z: number;
  lengthM: number;
  widthM: number;
  rotationY: number;
}

/** Split a lane polyline into straight boxes for the Three.js viewport. */
export function laneSegments(lane: SceneLane): LaneSegment[] {
  const segments: LaneSegment[] = [];
  for (let index = 1; index < lane.shape.length; index += 1) {
    const from = lane.shape[index - 1];
    const to = lane.shape[index];
    const dx = to.x - from.x;
    const dy = to.y - from.y;
    const length = Math.hypot(dx, dy);
    if (length < 0.01) continue;
    segments.push({
      x: (from.x + to.x) / 2,
      z: -(from.y + to.y) / 2,
      // Overlap the seam so tight curves show no gaps between pieces.
      lengthM: length + 0.05,
      widthM: lane.widthM,
      rotationY: Math.atan2(dy, dx),
    });
  }
  return segments;
}

export interface WorldPose {
  x: number;
  z: number;
  rotationY: number;
}

/**
 * Map a SUMO position and heading to Three.js coordinates.
 *
 * SUMO headings are degrees, 0 = north, clockwise. Vehicle meshes face +x, so
 * east (`angleDeg` 90) is `rotationY` 0 and north is +90 degrees.
 */
export function sumoToWorld(x: number, y: number, angleDeg: number): WorldPose {
  return {
    x,
    z: -y,
    rotationY: ((90 - angleDeg) * Math.PI) / 180,
  };
}
