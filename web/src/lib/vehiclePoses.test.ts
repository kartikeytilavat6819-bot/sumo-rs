import { describe, expect, it } from 'vitest';
import type { Snapshot, SnapshotVehicle } from './timeline';
import { QUEUE_WAITING_S, queueSummary } from './vehiclePoses';

function vehicle(overrides: Partial<SnapshotVehicle> = {}): SnapshotVehicle {
  return {
    id: 'car-1',
    typeId: 'car',
    x: 0,
    y: 0,
    angleDeg: 90,
    speedMps: 0.05,
    roadId: 'east',
    laneId: 'east_0',
    lanePositionM: 0,
    ...overrides,
  };
}

function snapshot(schemaVersion: number, vehicles: SnapshotVehicle[]): Snapshot {
  return { schemaVersion, simTimeMs: 1_000, vehicles, trafficLights: [] };
}

describe('queue summary', () => {
  it('counts a creeping vehicle that has waited long enough as queued', () => {
    const summary = queueSummary(
      snapshot(2, [
        vehicle({ id: 'creeping', speedMps: 1.5, waitingTimeS: QUEUE_WAITING_S }),
        vehicle({ id: 'rolling', speedMps: 1.5, waitingTimeS: 0.4 }),
      ]),
    );
    expect(summary.halted).toBe(1);
    expect(summary.worstRoadId).toBe('east');
    expect(summary.worstHalted).toBe(1);
  });

  it('falls back to the speed test when there is no waiting time', () => {
    expect(queueSummary(snapshot(1, [vehicle({ id: 'a' })])).halted).toBe(1);
    expect(queueSummary(snapshot(1, [vehicle({ id: 'a', speedMps: 1.5 })])).halted).toBe(0);
  });

  it('keeps the road with the most queued vehicles', () => {
    const summary = queueSummary(
      snapshot(2, [
        vehicle({ id: 'a', roadId: 'north' }),
        vehicle({ id: 'b', roadId: 'south', speedMps: 2, waitingTimeS: 4 }),
        vehicle({ id: 'c', roadId: 'south', speedMps: 2, waitingTimeS: 9 }),
      ]),
    );
    expect(summary.halted).toBe(3);
    expect(summary.worstRoadId).toBe('south');
    expect(summary.worstHalted).toBe(2);
  });
});
