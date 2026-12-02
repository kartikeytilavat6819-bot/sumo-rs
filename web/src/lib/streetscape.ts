/**
 * Procedural streetscape layout for the 3D viewport.
 *
 * Pure data, no WebGL: turns a parsed `net.xml` scene into triangle soups
 * (asphalt, markings, curbs, sidewalks, planting) and instance placements
 * (trees, shrubs, streetlights, shelters, ramps, buildings, signal heads).
 * Deterministic: the same network always yields the same streetscape.
 *
 * Coordinates: SUMO x/y in, Three.js world out (x, height, z = -y).
 * Offsets are measured to the LEFT of a lane's travel direction.
 */
import { ShapeUtils, Vector2 } from 'three';
import type { NetworkScene, SceneLane, ScenePoint } from './netScene';

/** Heights (m) of the stacked surfaces; spaced so the depth buffer separates them. */
export const HEIGHT = {
  junction: 0.02,
  road: 0.03,
  marking: 0.06,
  curb: 0.15,
  sidewalk: 0.15,
  planting: 0.14,
} as const;

/** Roadside band widths (m), outward from the road edge. */
export const SIDE = {
  curb: 0.15,
  buffer: 1.8,
  sidewalk: 2.2,
  setback: 3,
} as const;

const DASH_M = 3;
const DASH_GAP_M = 9;
const TREE_SPACING_M = 9;
const LIGHT_SPACING_M = 30;
const CLIP_STEP_M = 4;
const SIGNAL_REACH_M = 45;

export type Rgb = readonly [number, number, number];

export const COLORS = {
  asphalt: [0.2, 0.215, 0.225],
  junction: [0.19, 0.2, 0.21],
  busLane: [0.42, 0.17, 0.15],
  bikeLane: [0.2, 0.42, 0.28],
  white: [0.92, 0.92, 0.9],
  yellow: [0.93, 0.74, 0.18],
  curb: [0.72, 0.71, 0.68],
  sidewalk: [0.78, 0.77, 0.74],
  planting: [0.33, 0.45, 0.24],
  median: [0.36, 0.5, 0.26],
} as const satisfies Record<string, Rgb>;

/** Flat triangle list in world space with per-vertex colours. */
export interface TriangleSoup {
  positions: number[];
  colors: number[];
}

/** One instance: world position, yaw, per-axis size and a variant seed in [0, 1). */
export interface Placement {
  x: number;
  y: number;
  z: number;
  rotationY: number;
  sx: number;
  sy: number;
  sz: number;
  variant: number;
}

/** A signal head over one lane, lit from `links` of the live state string. */
export interface SignalHead extends Placement {
  laneId: string;
  links: { tlId: string; linkIndex: number }[];
}

export interface StreetscapeLayout {
  road: TriangleSoup;
  markings: TriangleSoup;
  curbs: TriangleSoup;
  sidewalks: TriangleSoup;
  planting: TriangleSoup;
  trees: Placement[];
  shrubs: Placement[];
  lights: Placement[];
  shelters: Placement[];
  ramps: Placement[];
  buildings: Placement[];
  signalPoles: Placement[];
  signalArms: Placement[];
  signalHeads: SignalHead[];
}

const emptySoup = (): TriangleSoup => ({ positions: [], colors: [] });

/** Deterministic 32-bit string hash (FNV-1a). */
export function hashString(value: string): number {
  let hash = 0x811c9dc5;
  for (let index = 0; index < value.length; index += 1) {
    hash ^= value.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193);
  }
  return hash >>> 0;
}

/** Small seeded PRNG (mulberry32) returning [0, 1). */
export function seededRandom(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Offset a polyline sideways (positive = left of travel), mitred at joints. */
export function offsetPolyline(shape: ScenePoint[], offset: number): ScenePoint[] {
  const points: ScenePoint[] = [];
  const count = shape.length;
  for (let index = 0; index < count; index += 1) {
    const previous = shape[Math.max(index - 1, 0)];
    const next = shape[Math.min(index + 1, count - 1)];
    const here = shape[index];
    const inX = here.x - previous.x;
    const inY = here.y - previous.y;
    const outX = next.x - here.x;
    const outY = next.y - here.y;
    const inLength = Math.hypot(inX, inY) || 1;
    const outLength = Math.hypot(outX, outY) || 1;
    let nx = -inY / inLength;
    let ny = inX / inLength;
    if (index === 0) {
      nx = -outY / outLength;
      ny = outX / outLength;
    } else if (index < count - 1) {
      const mx = nx - outY / outLength;
      const my = ny + outX / outLength;
      const mLength = Math.hypot(mx, my);
      if (mLength > 1e-6) {
        // Mitre length 1/cos(half angle), capped so hairpins do not spike.
        const scale = Math.min(2 / mLength, 3);
        nx = (mx / mLength) * scale;
        ny = (my / mLength) * scale;
      }
    }
    points.push({ x: here.x + nx * offset, y: here.y + ny * offset });
  }
  return points;
}

export function polylineLength(shape: ScenePoint[]): number {
  let total = 0;
  for (let index = 1; index < shape.length; index += 1) {
    total += Math.hypot(shape[index].x - shape[index - 1].x, shape[index].y - shape[index - 1].y);
  }
  return total;
}

export interface Station {
  x: number;
  y: number;
  /** Unit direction of travel. */
  dx: number;
  dy: number;
}

/** Point and heading at arc length `s`; extrapolates linearly past either end. */
export function stationAt(shape: ScenePoint[], s: number): Station {
  let remaining = s;
  const last = shape.length - 1;
  for (let index = 1; index <= last; index += 1) {
    const from = shape[index - 1];
    const to = shape[index];
    const length = Math.hypot(to.x - from.x, to.y - from.y);
    if (length < 1e-9) continue;
    if (remaining <= length || index === last) {
      const dx = (to.x - from.x) / length;
      const dy = (to.y - from.y) / length;
      return { x: from.x + dx * remaining, y: from.y + dy * remaining, dx, dy };
    }
    remaining -= length;
  }
  return { x: shape[0].x, y: shape[0].y, dx: 1, dy: 0 };
}

/** The part of a polyline between arc lengths [from, to]. */
function subPolyline(shape: ScenePoint[], from: number, to: number): ScenePoint[] {
  const start = stationAt(shape, from);
  const points: ScenePoint[] = [{ x: start.x, y: start.y }];
  let walked = 0;
  for (let index = 1; index < shape.length; index += 1) {
    walked += Math.hypot(shape[index].x - shape[index - 1].x, shape[index].y - shape[index - 1].y);
    if (walked > from && walked < to) points.push(shape[index]);
  }
  const end = stationAt(shape, to);
  points.push({ x: end.x, y: end.y });
  return points;
}

function pushVertex(soup: TriangleSoup, x: number, height: number, y: number, color: Rgb): void {
  soup.positions.push(x, height, -y);
  soup.colors.push(color[0], color[1], color[2]);
}

/**
 * Flat band between two offsets of `shape` (left > right). Triangles wind
 * counter-clockwise seen from above, so faces point +Y with single-sided materials.
 */
export function pushRibbon(
  soup: TriangleSoup,
  shape: ScenePoint[],
  leftOffset: number,
  rightOffset: number,
  height: number,
  color: Rgb,
): void {
  if (shape.length < 2) return;
  const left = offsetPolyline(shape, leftOffset);
  const right = offsetPolyline(shape, rightOffset);
  for (let index = 1; index < shape.length; index += 1) {
    const l0 = left[index - 1];
    const r0 = right[index - 1];
    const l1 = left[index];
    const r1 = right[index];
    pushVertex(soup, l0.x, height, l0.y, color);
    pushVertex(soup, r0.x, height, r0.y, color);
    pushVertex(soup, l1.x, height, l1.y, color);
    pushVertex(soup, r0.x, height, r0.y, color);
    pushVertex(soup, r1.x, height, r1.y, color);
    pushVertex(soup, l1.x, height, l1.y, color);
  }
}

/** Vertical face along `offset`; faces left of travel when `facingLeft`. */
function pushWall(
  soup: TriangleSoup,
  shape: ScenePoint[],
  offset: number,
  bottom: number,
  top: number,
  color: Rgb,
  facingLeft: boolean,
): void {
  const line = offsetPolyline(shape, offset);
  for (let index = 1; index < line.length; index += 1) {
    let a = line[index - 1];
    let b = line[index];
    if (!facingLeft) [a, b] = [b, a];
    pushVertex(soup, a.x, bottom, a.y, color);
    pushVertex(soup, b.x, bottom, b.y, color);
    pushVertex(soup, a.x, top, a.y, color);
    pushVertex(soup, b.x, bottom, b.y, color);
    pushVertex(soup, b.x, top, b.y, color);
    pushVertex(soup, a.x, top, a.y, color);
  }
}

/** Flat quad centred on `station`: `along` its direction, `across` it. */
function pushQuad(soup: TriangleSoup, station: Station, along: number, across: number, height: number, color: Rgb): void {
  const ax = station.dx * along * 0.5;
  const ay = station.dy * along * 0.5;
  const lx = -station.dy * across * 0.5;
  const ly = station.dx * across * 0.5;
  const shape = [
    { x: station.x - ax, y: station.y - ay },
    { x: station.x + ax, y: station.y + ay },
  ];
  // A two-point ribbon is exactly the quad, with the same winding guarantees.
  pushRibbon(soup, shape, Math.hypot(lx, ly), -Math.hypot(lx, ly), height, color);
}

/** Dashed line along `shape` at `offset`. */
function pushDashes(soup: TriangleSoup, shape: ScenePoint[], offset: number, width: number, color: Rgb): void {
  const line = offsetPolyline(shape, offset);
  const length = polylineLength(line);
  for (let s = DASH_GAP_M / 2; s + DASH_M <= length; s += DASH_M + DASH_GAP_M) {
    pushRibbon(soup, subPolyline(line, s, s + DASH_M), width / 2, -width / 2, HEIGHT.marking, color);
  }
}

/* Road occupancy: "is this point on a carriageway?" via a uniform grid. */

interface Capsule {
  ax: number;
  ay: number;
  bx: number;
  by: number;
  radius: number;
}

const GRID_CELL_M = 10;

export class RoadIndex {
  private readonly cells = new Map<string, Capsule[]>();
  private readonly polygons: ScenePoint[][] = [];

  constructor(network: NetworkScene) {
    for (const lane of network.lanes) {
      for (let index = 1; index < lane.shape.length; index += 1) {
        const a = lane.shape[index - 1];
        const b = lane.shape[index];
        this.insert({ ax: a.x, ay: a.y, bx: b.x, by: b.y, radius: lane.widthM / 2 });
      }
    }
    for (const junction of network.junctions) {
      if (junction.shape.length >= 3) this.polygons.push(junction.shape);
    }
  }

  private insert(capsule: Capsule): void {
    const pad = capsule.radius;
    const x0 = Math.floor((Math.min(capsule.ax, capsule.bx) - pad) / GRID_CELL_M);
    const x1 = Math.floor((Math.max(capsule.ax, capsule.bx) + pad) / GRID_CELL_M);
    const y0 = Math.floor((Math.min(capsule.ay, capsule.by) - pad) / GRID_CELL_M);
    const y1 = Math.floor((Math.max(capsule.ay, capsule.by) + pad) / GRID_CELL_M);
    for (let cx = x0; cx <= x1; cx += 1) {
      for (let cy = y0; cy <= y1; cy += 1) {
        const key = `${cx},${cy}`;
        const list = this.cells.get(key);
        if (list) list.push(capsule);
        else this.cells.set(key, [capsule]);
      }
    }
  }

  /** True when (x, y) is within `margin` m of any lane, or inside a junction outline. */
  occupied(x: number, y: number, margin = 0): boolean {
    const reach = Math.ceil(margin / GRID_CELL_M);
    const cx = Math.floor(x / GRID_CELL_M);
    const cy = Math.floor(y / GRID_CELL_M);
    for (let ox = -reach; ox <= reach; ox += 1) {
      for (let oy = -reach; oy <= reach; oy += 1) {
        const list = this.cells.get(`${cx + ox},${cy + oy}`);
        if (!list) continue;
        for (const capsule of list) {
          if (distanceToSegment(x, y, capsule) < capsule.radius + margin) return true;
        }
      }
    }
    return this.polygons.some((polygon) => pointInPolygon(x, y, polygon));
  }
}

function distanceToSegment(x: number, y: number, capsule: Capsule): number {
  const vx = capsule.bx - capsule.ax;
  const vy = capsule.by - capsule.ay;
  const lengthSq = vx * vx + vy * vy;
  const t = lengthSq === 0 ? 0 : Math.max(0, Math.min(1, ((x - capsule.ax) * vx + (y - capsule.ay) * vy) / lengthSq));
  return Math.hypot(x - (capsule.ax + vx * t), y - (capsule.ay + vy * t));
}

function pointInPolygon(x: number, y: number, polygon: ScenePoint[]): boolean {
  let inside = false;
  for (let index = 0, previous = polygon.length - 1; index < polygon.length; previous = index, index += 1) {
    const a = polygon[index];
    const b = polygon[previous];
    if (a.y > y !== b.y > y && x < ((b.x - a.x) * (y - a.y)) / (b.y - a.y) + a.x) inside = !inside;
  }
  return inside;
}

interface EdgeGroup {
  id: string;
  /** Vehicular lanes, rightmost first. */
  lanes: SceneLane[];
  /** Pedestrian-only lanes (netconvert sidewalks). */
  walkLanes: SceneLane[];
}

const allows = (lane: SceneLane, vClass: string) => lane.allow.split(/\s+/).includes(vClass);
const isWalkOnly = (lane: SceneLane) => lane.allow.trim() === 'pedestrian';
export const isBusLane = (lane: SceneLane) => allows(lane, 'bus') && !allows(lane, 'passenger');
const isBikeLane = (lane: SceneLane) => lane.allow.trim() === 'bicycle';

function groupEdges(network: NetworkScene): EdgeGroup[] {
  // determinism: Map insertion order follows the net.xml order.
  const groups = new Map<string, EdgeGroup>();
  for (const lane of network.lanes) {
    if (lane.edgeFunction !== '') continue;
    let group = groups.get(lane.edgeId);
    if (!group) {
      group = { id: lane.edgeId, lanes: [], walkLanes: [] };
      groups.set(lane.edgeId, group);
    }
    (isWalkOnly(lane) ? group.walkLanes : group.lanes).push(lane);
  }
  const result = [...groups.values()].filter((group) => group.lanes.length > 0);
  for (const group of result) {
    // Order lanes right→left by where they actually lie (lane 0 is rightmost in SUMO,
    // but hand-written nets get this wrong); ties fall back to the index.
    const reference = stationAt(group.lanes[0].shape, polylineLength(group.lanes[0].shape) / 2);
    const lateral = (lane: SceneLane) => {
      const point = stationAt(lane.shape, polylineLength(lane.shape) / 2);
      return -(point.x - reference.x) * reference.dy + (point.y - reference.y) * reference.dx;
    };
    group.lanes.sort((left, right) => lateral(left) - lateral(right) || left.index - right.index);
  }
  return result;
}

function place(
  station: Station,
  offset: number,
  height: number,
  size: readonly [number, number, number],
  variant: number,
  yawOffset = 0,
): Placement {
  const y = station.y + station.dx * offset;
  return {
    x: station.x - station.dy * offset,
    y: height,
    z: -y,
    rotationY: Math.atan2(station.dy, station.dx) + yawOffset,
    sx: size[0],
    sy: size[1],
    sz: size[2],
    variant,
  };
}

/** Lay out the whole streetscape for a network. */
export function buildStreetscape(network: NetworkScene): StreetscapeLayout {
  const layout: StreetscapeLayout = {
    road: emptySoup(),
    markings: emptySoup(),
    curbs: emptySoup(),
    sidewalks: emptySoup(),
    planting: emptySoup(),
    trees: [],
    shrubs: [],
    lights: [],
    shelters: [],
    ramps: [],
    buildings: [],
    signalPoles: [],
    signalArms: [],
    signalHeads: [],
  };
  const roads = new RoadIndex(network);
  const hasCrossings = network.lanes.some((lane) => lane.edgeFunction === 'crossing');
  const signalJunctions = network.junctions.filter((junction) => junction.type.startsWith('traffic_light'));
  const linksByLane = new Map<string, { tlId: string; linkIndex: number }[]>();
  for (const link of network.signalLinks) {
    const entry = { tlId: link.tlId, linkIndex: link.linkIndex };
    const list = linksByLane.get(link.fromLaneId);
    if (list) list.push(entry);
    else linksByLane.set(link.fromLaneId, [entry]);
  }
  const buildingCells = new Set<string>();

  for (const junction of network.junctions) {
    if (junction.shape.length < 3) continue;
    const contour = junction.shape.map((point) => new Vector2(point.x, point.y));
    if (contour.length > 3 && contour[0].equals(contour[contour.length - 1])) contour.pop();
    // Up-facing faces need CCW in SUMO x/y (see pushRibbon).
    const flip = ShapeUtils.isClockWise(contour);
    for (const [a, b, c] of ShapeUtils.triangulateShape(contour, [])) {
      for (const index of flip ? [a, c, b] : [a, b, c]) {
        pushVertex(layout.road, contour[index].x, HEIGHT.junction, contour[index].y, COLORS.junction);
      }
    }
  }

  // Internal, crossing and walking-area lanes are paved but carry no furniture.
  for (const lane of network.lanes) {
    if (lane.edgeFunction === '') continue;
    const half = lane.widthM / 2;
    if (lane.edgeFunction === 'walkingarea') {
      pushRibbon(layout.sidewalks, lane.shape, half, -half, HEIGHT.junction, COLORS.sidewalk);
      continue;
    }
    pushRibbon(layout.road, lane.shape, half, -half, HEIGHT.junction, COLORS.junction);
    if (lane.edgeFunction === 'crossing') {
      const length = polylineLength(lane.shape);
      for (let s = 0.5; s < length - 0.25; s += 1) {
        pushQuad(layout.markings, stationAt(lane.shape, s), 0.5, lane.widthM, HEIGHT.marking, COLORS.white);
      }
    }
  }

  for (const edge of groupEdges(network)) {
    const random = seededRandom(hashString(edge.id));
    const right = edge.lanes[0];
    const axis = right.shape;
    const length = polylineLength(axis);
    // Lane-centre offsets from the right lane's centreline.
    const centres = [0];
    for (let index = 1; index < edge.lanes.length; index += 1) {
      centres.push(centres[index - 1] + edge.lanes[index - 1].widthM / 2 + edge.lanes[index].widthM / 2);
    }
    const rightEdge = -right.widthM / 2;
    const leftEdge = centres[centres.length - 1] + edge.lanes[edge.lanes.length - 1].widthM / 2;

    for (const lane of edge.lanes) {
      const colour = isBusLane(lane) ? COLORS.busLane : isBikeLane(lane) ? COLORS.bikeLane : COLORS.asphalt;
      pushRibbon(layout.road, lane.shape, lane.widthM / 2 + 0.02, -lane.widthM / 2 - 0.02, HEIGHT.road, colour);
    }
    for (let index = 1; index < edge.lanes.length; index += 1) {
      const lane = edge.lanes[index - 1];
      pushDashes(layout.markings, lane.shape, lane.widthM / 2, 0.12, COLORS.white);
    }
    pushRibbon(layout.markings, axis, rightEdge + 0.27, rightEdge + 0.15, HEIGHT.marking, COLORS.white);

    const midpoint = stationAt(axis, length / 2);
    const probe = (offset: number) =>
      roads.occupied(midpoint.x - midpoint.dy * offset, midpoint.y + midpoint.dx * offset);
    const twoWay = probe(leftEdge + 1.5) || probe(leftEdge + 4);
    if (twoWay) {
      // Each direction draws its half of the double yellow centre line.
      pushRibbon(layout.markings, axis, leftEdge - 0.08, leftEdge - 0.2, HEIGHT.marking, COLORS.yellow);
      let gap = 0;
      for (let offset = 0.5; offset <= 8 && !probe(leftEdge + offset); offset += 0.5) gap = offset;
      if (gap >= 1) {
        // A gap before the opposing carriageway becomes a planted median; each side fills half.
        const half = gap / 2;
        pushRibbon(layout.planting, axis, leftEdge + half, leftEdge, HEIGHT.planting, COLORS.median);
        pushWall(layout.curbs, axis, leftEdge, HEIGHT.road, HEIGHT.curb, COLORS.curb, false);
        for (let s = 5; s < length - 5; s += 3.5) {
          layout.shrubs.push(place(stationAt(axis, s), leftEdge + half * 0.55, HEIGHT.planting, [0.8, 0.7, 0.8], random()));
        }
      }
    } else {
      pushRibbon(layout.markings, axis, leftEdge - 0.15, leftEdge - 0.27, HEIGHT.marking, COLORS.white);
    }

    // Roadside: right always, left only on one-way streets.
    const sides: { sign: 1 | -1; base: number }[] = [{ sign: -1, base: rightEdge }];
    if (!twoWay) sides.push({ sign: 1, base: leftEdge });
    for (const side of sides) layoutSide(layout, roads, edge, axis, length, side.base, side.sign, random, buildingCells);

    // Crosswalks, stop lines, curb ramps and signal heads at signalised ends.
    const nearSignal = (point: ScenePoint) =>
      signalJunctions.some((junction) => Math.hypot(junction.x - point.x, junction.y - point.y) < SIGNAL_REACH_M);
    const width = leftEdge - rightEdge;
    const centreOffset = (leftEdge + rightEdge) / 2;
    for (const end of ['start', 'end'] as const) {
      if (!nearSignal(end === 'end' ? axis[axis.length - 1] : axis[0])) continue;
      const crossAt = end === 'end' ? length + 2.5 : -2.5;
      if (!hasCrossings) {
        const station = stationAt(axis, crossAt);
        for (let k = rightEdge + 0.6; k < leftEdge - 0.3; k += 1) {
          pushQuad(layout.markings, { ...station, x: station.x - station.dy * k, y: station.y + station.dx * k }, 3, 0.5, HEIGHT.marking, COLORS.white);
        }
        for (const side of sides) {
          const offset = side.base + side.sign * 0.9;
          // Probe just inside the edge: the ramp itself sits in the (possibly shapeless) junction.
          const inside = place(stationAt(axis, end === 'end' ? length - 1 : 1), offset, 0, [1, 1, 1], 0);
          if (!roads.occupied(inside.x, -inside.z)) layout.ramps.push(place(station, offset, HEIGHT.road, [3, 1, 1.2], 0));
        }
      }
      if (end !== 'end') continue;
      const stop = stationAt(axis, length - 0.3);
      pushQuad(layout.markings, { ...stop, x: stop.x - stop.dy * centreOffset, y: stop.y + stop.dx * centreOffset }, 0.45, width, HEIGHT.marking, COLORS.white);
      const poleStation = stationAt(axis, length + 0.5);
      const poleOffset = rightEdge - SIDE.curb - 0.6;
      layout.signalPoles.push(place(poleStation, poleOffset, 0, [0.18, 6.2, 0.18], 0));
      const armLength = leftEdge - 0.5 - poleOffset;
      layout.signalArms.push(place(poleStation, poleOffset + armLength / 2, 6, [0.14, 0.14, armLength], 0));
      edge.lanes.forEach((lane, index) => {
        layout.signalHeads.push({
          ...place(poleStation, centres[index], 5.3, [0.4, 1.1, 0.35], 0),
          laneId: lane.id,
          links: linksByLane.get(lane.id) ?? [],
        });
      });
    }
  }

  return layout;
}

/** Curb, planting buffer, sidewalk, trees, lights, shrubs, shelter and buildings on one side. */
function layoutSide(
  layout: StreetscapeLayout,
  roads: RoadIndex,
  edge: EdgeGroup,
  axis: ScenePoint[],
  length: number,
  base: number,
  sign: 1 | -1,
  random: () => number,
  buildingCells: Set<string>,
): void {
  const at = (distance: number) => base + sign * distance;
  const hasWalkLanes = edge.walkLanes.length > 0;
  const bufferOuter = SIDE.curb + SIDE.buffer;
  const walkOuter = bufferOuter + SIDE.sidewalk;
  const facesRoad = sign === -1;

  // Bands go down in short pieces so they stop where another road starts.
  for (let s = 0; s < length; s += CLIP_STEP_M) {
    const to = Math.min(s + CLIP_STEP_M, length);
    const mid = stationAt(axis, (s + to) / 2);
    const clear = (distance: number) => !roads.occupied(mid.x - mid.dy * at(distance), mid.y + mid.dx * at(distance));
    if (!clear(SIDE.curb + 0.05)) continue;
    const piece = subPolyline(axis, s, to);
    const band = (from: number, until: number, height: number, colour: Rgb, soup: TriangleSoup) =>
      pushRibbon(soup, piece, Math.max(at(from), at(until)), Math.min(at(from), at(until)), height, colour);
    band(0, SIDE.curb, HEIGHT.curb, COLORS.curb, layout.curbs);
    pushWall(layout.curbs, piece, base, HEIGHT.road, HEIGHT.curb, COLORS.curb, !facesRoad);
    if (hasWalkLanes) continue;
    if (clear(bufferOuter - 0.2)) band(SIDE.curb, bufferOuter, HEIGHT.planting, COLORS.planting, layout.planting);
    if (clear(walkOuter - 0.2)) band(bufferOuter, walkOuter, HEIGHT.sidewalk, COLORS.sidewalk, layout.sidewalks);
  }
  if (hasWalkLanes) return;

  const furniture = at((SIDE.curb + bufferOuter) / 2);
  const free = (station: Station, offset: number, margin: number) =>
    !roads.occupied(station.x - station.dy * offset, station.y + station.dx * offset, margin);
  const lightStations: number[] = [];
  for (let s = 4; s < length - 4; s += LIGHT_SPACING_M) {
    const station = stationAt(axis, s);
    if (!free(station, furniture, 0.3)) continue;
    lightStations.push(s);
    layout.lights.push(place(station, furniture, HEIGHT.planting, [1, 1, 1], 0, facesRoad ? 0 : Math.PI));
  }
  for (let s = 8; s < length - 8; s += TREE_SPACING_M) {
    if (lightStations.some((light) => Math.abs(light - s) < 3)) continue;
    const station = stationAt(axis, s);
    if (!free(station, furniture, 0.5)) continue;
    const scale = 0.85 + random() * 0.4;
    layout.trees.push(place(station, furniture, HEIGHT.planting, [scale, scale, scale], random()));
    const shrubAt = s + TREE_SPACING_M / 2;
    const shrubStation = stationAt(axis, shrubAt);
    if (shrubAt < length - 8 && free(shrubStation, furniture, 0.3)) {
      layout.shrubs.push(place(shrubStation, furniture, HEIGHT.planting, [1.1, 0.6, 0.8], random()));
    }
  }

  if (facesRoad && edge.lanes.some(isBusLane) && length > 40) {
    const station = stationAt(axis, length * 0.6);
    const offset = at(walkOuter - 0.9);
    if (free(station, offset, 0.5)) {
      layout.shelters.push(place(station, offset, HEIGHT.sidewalk, [1, 1, 1], 0, facesRoad ? 0 : Math.PI));
    }
  }

  // Building lots along the frontage, skipped wherever they would touch a road.
  let s = 4 + random() * 6;
  while (s < length - 4) {
    const frontage = 10 + random() * 12;
    const depth = 10 + random() * 10;
    const height = 6 + random() * random() * 22;
    const offset = at(walkOuter + SIDE.setback + depth / 2);
    const station = stationAt(axis, s + frontage / 2);
    const cx = station.x - station.dy * offset;
    const cy = station.y + station.dx * offset;
    const cell = `${Math.round(cx / 8)},${Math.round(cy / 8)}`;
    if (!buildingCells.has(cell) && !roads.occupied(cx, cy, Math.hypot(frontage, depth) / 2 + 2)) {
      buildingCells.add(cell);
      layout.buildings.push(place(station, offset, 0, [frontage, height, depth], random()));
    }
    s += frontage + 2 + random() * 4;
  }
}
