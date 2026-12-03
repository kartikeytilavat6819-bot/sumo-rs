/**
 * Recorded snapshot timeline.
 *
 * The bridge sends one snapshot per simulation step (see
 * `crates/sumo_api/README.md`: `schemaVersion`, `simTimeMs`, `vehicles`,
 * `trafficLights`). The browser never re-simulates: it records the frames it
 * receives and interpolates between them for playback.
 */

/** One `Snapshot` payload, matching the P11 contract. */
export interface SnapshotVehicle {
  id: string;
  typeId: string;
  x: number;
  y: number;
  angleDeg: number;
  speedMps: number;
  roadId: string;
  laneId: string;
  lanePositionM: number;
  /** Accumulated waiting time in seconds (schema 2); absent when unknown. */
  waitingTimeS?: number;
}

export interface SnapshotTrafficLight {
  id: string;
  phaseIndex: number;
  phaseName: string;
  state: string;
}

export interface Snapshot {
  schemaVersion: number;
  simTimeMs: number;
  vehicles: SnapshotVehicle[];
  trafficLights: SnapshotTrafficLight[];
}

/** A display state at an arbitrary time, interpolated from two snapshots. */
export interface Frame {
  simTimeMs: number;
  vehicles: SnapshotVehicle[];
  trafficLights: SnapshotTrafficLight[];
}

function lerp(from: number, to: number, t: number): number {
  return from + (to - from) * t;
}

/** Interpolate headings along the shortest arc so 350 -> 10 passes through 0. */
export function lerpAngleDeg(from: number, to: number, t: number): number {
  const delta = ((to - from + 540) % 360) - 180;
  return from + delta * t;
}

/**
 * Interpolate between two recorded snapshots. Vehicles missing from the
 * earlier frame use the later pose unchanged; vehicles that disappeared are
 * dropped, because the later snapshot is authoritative.
 *
 * `t` is clamped to [0, 1].
 */
export function interpolateSnapshots(before: Snapshot, after: Snapshot, t: number): Frame {
  const clamped = Math.max(0, Math.min(1, t));
  const previous = new Map(before.vehicles.map((vehicle) => [vehicle.id, vehicle]));
  const vehicles = after.vehicles.map((vehicle) => {
    const earlier = previous.get(vehicle.id);
    if (!earlier) return vehicle;
    return {
      ...vehicle,
      x: lerp(earlier.x, vehicle.x, clamped),
      y: lerp(earlier.y, vehicle.y, clamped),
      angleDeg: lerpAngleDeg(earlier.angleDeg, vehicle.angleDeg, clamped),
      speedMps: lerp(earlier.speedMps, vehicle.speedMps, clamped),
      lanePositionM: lerp(earlier.lanePositionM, vehicle.lanePositionM, clamped),
    };
  });
  return {
    simTimeMs: lerp(before.simTimeMs, after.simTimeMs, clamped),
    vehicles,
    // Signal states are discrete; the later step is the one in effect.
    trafficLights: after.trafficLights,
  };
}

/**
 * Display state at `timeMs`, interpolating between the surrounding recorded
 * snapshots. Times outside the recording clamp to its ends. Returns `null`
 * with no frames.
 *
 * `frames` must be sorted by `simTimeMs` (the bridge sends steps in order).
 */
export function frameAt(frames: Snapshot[], timeMs: number): Frame | null {
  if (frames.length === 0) return null;
  const first = frames[0];
  if (timeMs <= first.simTimeMs) {
    return { simTimeMs: first.simTimeMs, vehicles: first.vehicles, trafficLights: first.trafficLights };
  }
  const last = frames[frames.length - 1];
  if (timeMs >= last.simTimeMs) {
    return { simTimeMs: last.simTimeMs, vehicles: last.vehicles, trafficLights: last.trafficLights };
  }
  let low = 0;
  let high = frames.length - 1;
  while (high - low > 1) {
    const middle = (low + high) >> 1;
    if (frames[middle].simTimeMs <= timeMs) low = middle;
    else high = middle;
  }
  const before = frames[low];
  const after = frames[high];
  const span = after.simTimeMs - before.simTimeMs;
  const t = span === 0 ? 1 : (timeMs - before.simTimeMs) / span;
  return interpolateSnapshots(before, after, t);
}

/** Time of the first recorded step, or 0. */
export function firstTimeMs(frames: Snapshot[]): number {
  return frames.length === 0 ? 0 : frames[0].simTimeMs;
}

/** Time of the latest recorded step, or 0. */
export function lastTimeMs(frames: Snapshot[]): number {
  return frames.length === 0 ? 0 : frames[frames.length - 1].simTimeMs;
}

/**
 * Next distinct step time after `timeMs`, clamped to the recording. Used by
 * the step control; returns `timeMs` unchanged for an empty timeline.
 */
export function nextStepMs(frames: Snapshot[], timeMs: number): number {
  for (const frame of frames) {
    if (frame.simTimeMs > timeMs) return frame.simTimeMs;
  }
  return lastTimeMs(frames);
}

/** Step before `timeMs`, clamped to the recording. */
export function previousStepMs(frames: Snapshot[], timeMs: number): number {
  for (let index = frames.length - 1; index >= 0; index -= 1) {
    if (frames[index].simTimeMs < timeMs) return frames[index].simTimeMs;
  }
  return firstTimeMs(frames);
}
