import { describe, expect, it } from 'vitest';
import type { Snapshot, SnapshotVehicle } from './timeline';
import {
  firstTimeMs,
  frameAt,
  interpolateSnapshots,
  lastTimeMs,
  lerpAngleDeg,
  nextStepMs,
  previousStepMs,
} from './timeline';

function vehicle(overrides: Partial<SnapshotVehicle> = {}): SnapshotVehicle {
  return {
    id: 'car-1',
    typeId: 'car',
    x: 0,
    y: 0,
    angleDeg: 90,
    speedMps: 10,
    roadId: 'east',
    laneId: 'east_0',
    lanePositionM: 0,
    ...overrides,
  };
}

function snapshot(
  simTimeMs: number,
  vehicles: SnapshotVehicle[],
  state = 'GGrr',
): Snapshot {
  return {
    schemaVersion: 1,
    simTimeMs,
    vehicles,
    trafficLights: [{ id: 'tls', phaseIndex: 0, phaseName: 'phase', state }],
  };
}

describe('snapshot timeline', () => {
  const first = snapshot(1_000, [vehicle(), vehicle({ id: 'bus-1', typeId: 'bus', x: 20 })]);
  const second = snapshot(
    2_000,
    [vehicle({ x: 10, lanePositionM: 10, speedMps: 12 }), vehicle({ id: 'bike-1', typeId: 'bike', x: 5 })],
    'yyrr',
  );

  it('returns null for an empty recording', () => {
    expect(frameAt([], 0)).toBeNull();
    expect(firstTimeMs([])).toBe(0);
    expect(lastTimeMs([])).toBe(0);
  });

  it('interpolates vehicle pose, speed and lane position between steps', () => {
    const frame = interpolateSnapshots(first, second, 0.5);
    const car = frame.vehicles.find((entry) => entry.id === 'car-1');
    expect(car).toBeDefined();
    expect(car!.x).toBeCloseTo(5);
    expect(car!.lanePositionM).toBeCloseTo(5);
    expect(car!.speedMps).toBeCloseTo(11);
    expect(frame.simTimeMs).toBeCloseTo(1_500);
  });

  it('uses the later pose for vehicles that just appeared and drops departed ones', () => {
    const frame = interpolateSnapshots(first, second, 0.25);
    expect(frame.vehicles.map((entry) => entry.id).sort()).toEqual(['bike-1', 'car-1']);
    expect(frame.vehicles.find((entry) => entry.id === 'bike-1')!.x).toBe(5);
  });

  it('takes signal states from the later step because they are discrete', () => {
    expect(interpolateSnapshots(first, second, 0.1).trafficLights[0].state).toBe('yyrr');
  });

  it('interpolates headings along the shortest arc', () => {
    expect(lerpAngleDeg(350, 10, 0.5)).toBeCloseTo(360);
    expect(lerpAngleDeg(10, 350, 0.5)).toBeCloseTo(0);
    expect(lerpAngleDeg(90, 180, 0.5)).toBeCloseTo(135);
  });

  it('clamps to the recorded range and picks the surrounding steps', () => {
    const frames = [first, second, snapshot(3_000, [vehicle({ x: 30 })])];
    expect(frameAt(frames, 0)!.simTimeMs).toBe(1_000);
    expect(frameAt(frames, 9_999)!.simTimeMs).toBe(3_000);
    expect(frameAt(frames, 1_500)!.vehicles[0].x).toBeCloseTo(5);
    expect(frameAt(frames, 2_500)!.vehicles[0].x).toBeCloseTo(20);
  });

  it('steps forward and backward between recorded step times', () => {
    const frames = [first, second, snapshot(3_000, [])];
    expect(nextStepMs(frames, 1_000)).toBe(2_000);
    expect(nextStepMs(frames, 2_500)).toBe(3_000);
    expect(nextStepMs(frames, 3_000)).toBe(3_000);
    expect(previousStepMs(frames, 3_000)).toBe(2_000);
    expect(previousStepMs(frames, 1_000)).toBe(1_000);
    expect(nextStepMs([], 0)).toBe(0);
  });
});
