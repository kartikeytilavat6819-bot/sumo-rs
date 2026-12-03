/**
 * Allocation-free vehicle interpolation for the render loop.
 *
 * `frameAt` (timeline.ts) builds new objects per call, which is fine for React
 * at 10 Hz but not inside `requestAnimationFrame`. `PoseBuffer.write` fills
 * preallocated typed arrays instead; the only allocations are one id→index map
 * per recorded snapshot (cached) and capacity doubling when the fleet grows.
 */
import { HALT_SPEED_MPS } from './results';
import { lerpAngleDeg, type Snapshot } from './timeline';

export const KIND_CAR = 0;
export const KIND_BUS = 1;
export const KIND_BIKE = 2;
export type VehicleKind = typeof KIND_CAR | typeof KIND_BUS | typeof KIND_BIKE;

const kindCache = new Map<string, VehicleKind>();

/** Silhouette class from a SUMO type id (cached per type id). */
export function vehicleKind(typeId: string): VehicleKind {
  let kind = kindCache.get(typeId);
  if (kind === undefined) {
    kind = /bus|coach|tram/i.test(typeId) ? KIND_BUS : /bike|bicycle|cycl/i.test(typeId) ? KIND_BIKE : KIND_CAR;
    kindCache.set(typeId, kind);
  }
  return kind;
}

const indexCache = new WeakMap<Snapshot, Map<string, number>>();

function indexOf(snapshot: Snapshot): Map<string, number> {
  let index = indexCache.get(snapshot);
  if (!index) {
    index = new Map();
    snapshot.vehicles.forEach((vehicle, position) => index!.set(vehicle.id, position));
    indexCache.set(snapshot, index);
  }
  return index;
}

/** Index of the last snapshot at or before `timeMs` (clamped to the recording). */
export function bracketIndex(frames: Snapshot[], timeMs: number): number {
  let low = 0;
  let high = frames.length - 1;
  if (high <= 0 || timeMs <= frames[0].simTimeMs) return 0;
  if (timeMs >= frames[high].simTimeMs) return high;
  while (high - low > 1) {
    const middle = (low + high) >> 1;
    if (frames[middle].simTimeMs <= timeMs) low = middle;
    else high = middle;
  }
  return low;
}

export class PoseBuffer {
  capacity = 0;
  count = 0;
  x = new Float32Array(0);
  y = new Float32Array(0);
  angleDeg = new Float32Array(0);
  speedMps = new Float32Array(0);
  kind = new Uint8Array(0);
  ids: string[] = [];
  laneIds: string[] = [];
  /** The snapshot whose vehicle set is shown (the later one of the bracket). */
  current: Snapshot | null = null;

  constructor(capacity = 256) {
    this.reserve(capacity);
  }

  private reserve(capacity: number): void {
    if (capacity <= this.capacity) return;
    const grow = <T extends Float32Array | Uint8Array>(old: T, make: (n: number) => T) => {
      const next = make(capacity);
      next.set(old);
      return next;
    };
    this.x = grow(this.x, (n) => new Float32Array(n));
    this.y = grow(this.y, (n) => new Float32Array(n));
    this.angleDeg = grow(this.angleDeg, (n) => new Float32Array(n));
    this.speedMps = grow(this.speedMps, (n) => new Float32Array(n));
    this.kind = grow(this.kind, (n) => new Uint8Array(n));
    this.capacity = capacity;
  }

  /**
   * Fill the buffer with the display state at `timeMs`, interpolating like
   * `frameAt`: vehicles in the later snapshot, posed between the two steps.
   */
  write(frames: Snapshot[], timeMs: number): void {
    if (frames.length === 0) {
      this.count = 0;
      this.current = null;
      return;
    }
    const low = bracketIndex(frames, timeMs);
    const high = Math.min(low + 1, frames.length - 1);
    const before = frames[low];
    const after = timeMs <= before.simTimeMs || high === low ? before : frames[high];
    const span = after.simTimeMs - before.simTimeMs;
    const t = span <= 0 ? 1 : Math.max(0, Math.min(1, (timeMs - before.simTimeMs) / span));
    const previous = after === before ? null : indexOf(before);
    const vehicles = after.vehicles;
    if (vehicles.length > this.capacity) this.reserve(Math.max(vehicles.length, this.capacity * 2));
    for (let index = 0; index < vehicles.length; index += 1) {
      const vehicle = vehicles[index];
      const earlierIndex = previous?.get(vehicle.id);
      const earlier = earlierIndex === undefined ? undefined : before.vehicles[earlierIndex];
      if (earlier) {
        this.x[index] = earlier.x + (vehicle.x - earlier.x) * t;
        this.y[index] = earlier.y + (vehicle.y - earlier.y) * t;
        this.angleDeg[index] = lerpAngleDeg(earlier.angleDeg, vehicle.angleDeg, t);
        this.speedMps[index] = earlier.speedMps + (vehicle.speedMps - earlier.speedMps) * t;
      } else {
        this.x[index] = vehicle.x;
        this.y[index] = vehicle.y;
        this.angleDeg[index] = vehicle.angleDeg;
        this.speedMps[index] = vehicle.speedMps;
      }
      this.kind[index] = vehicleKind(vehicle.typeId);
      this.ids[index] = vehicle.id;
      this.laneIds[index] = vehicle.laneId;
    }
    this.count = vehicles.length;
    this.current = after;
  }
}

export interface QueueSummary {
  /** Vehicles queued in this snapshot: halted, or waiting long enough while creeping. */
  halted: number;
  /** Road with the most queued vehicles, or null when nothing is queued. */
  worstRoadId: string | null;
  worstHalted: number;
}

/** A vehicle that has waited this long counts as queued even if it still creeps. */
export const QUEUE_WAITING_S = 1;

const queueCache = new WeakMap<Snapshot, QueueSummary>();

/** Queued vehicles per road for one snapshot (cached; computed once per step). */
export function queueSummary(snapshot: Snapshot): QueueSummary {
  const cached = queueCache.get(snapshot);
  if (cached) return cached;
  const perRoad = new Map<string, number>();
  let halted = 0;
  for (const vehicle of snapshot.vehicles) {
    // Without a waiting time (v1 payload) this is exactly the old speed test.
    if (vehicle.speedMps > HALT_SPEED_MPS && (vehicle.waitingTimeS ?? 0) < QUEUE_WAITING_S) continue;
    halted += 1;
    perRoad.set(vehicle.roadId, (perRoad.get(vehicle.roadId) ?? 0) + 1);
  }
  let worstRoadId: string | null = null;
  let worstHalted = 0;
  // determinism: ties keep the road seen first in the snapshot.
  for (const [roadId, count] of perRoad) {
    if (count > worstHalted) {
      worstRoadId = roadId;
      worstHalted = count;
    }
  }
  const summary = { halted, worstRoadId, worstHalted };
  queueCache.set(snapshot, summary);
  return summary;
}
