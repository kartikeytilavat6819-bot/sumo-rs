import { describe, expect, it } from 'vitest';
import { baselineScenario, experimentScenario } from '../data/mockScenario';
import {
  BIKE_LANE_WIDTH_M,
  BUS_LANE_WIDTH_M,
  ROAD_LENGTH_M,
  chartPoints,
  createMockVehicles,
  metricAt,
  roadWidthM,
  signalAt,
  vehiclePose,
} from './mockSimulation';
import { formatClock, formatMetric } from './format';

describe('mock intersection model', () => {
  it('derives road width from both directions and optional facilities', () => {
    expect(roadWidthM(baselineScenario.crossSection)).toBe(14);
    expect(roadWidthM(experimentScenario.crossSection)).toBeCloseTo(
      experimentScenario.crossSection.lanesPerDirection * experimentScenario.crossSection.laneWidthM * 2 +
        BUS_LANE_WIDTH_M * 2 +
        BIKE_LANE_WIDTH_M * 2,
    );
  });

  it('creates deterministic vehicles and adds facilities only when enabled', () => {
    const first = createMockVehicles(experimentScenario.crossSection, experimentScenario.demand, 42);
    const second = createMockVehicles(experimentScenario.crossSection, experimentScenario.demand, 42);
    expect(first).toEqual(second);
    expect(first.some((vehicle) => vehicle.kind === 'bus')).toBe(true);
    expect(first.filter((vehicle) => vehicle.kind === 'bike')).toHaveLength(4);
    expect(
      createMockVehicles(baselineScenario.crossSection, baselineScenario.demand, 42).some(
        (vehicle) => vehicle.kind === 'bike',
      ),
    ).toBe(false);
  });

  it('wraps vehicle positions and replays the same pose at the same time', () => {
    const vehicle = createMockVehicles(baselineScenario.crossSection, baselineScenario.demand, 42)[0];
    const pose = vehiclePose(vehicle, baselineScenario.crossSection, 123.5);
    expect(pose).toEqual(vehiclePose(vehicle, baselineScenario.crossSection, 123.5));
    expect(Math.abs(pose.x)).toBeLessThanOrEqual(ROAD_LENGTH_M / 2);
    expect(Math.abs(pose.z)).toBeLessThan(ROAD_LENGTH_M / 2);
  });

  it('cycles signals every 32 seconds including all-red clearance', () => {
    expect(signalAt(0)).toMatchObject({ ns: 'green', ew: 'red' });
    expect(signalAt(16)).toMatchObject({ ns: 'red', ew: 'red' });
    expect(signalAt(18)).toMatchObject({ ns: 'red', ew: 'green' });
    expect(signalAt(32)).toEqual(signalAt(0));
    expect(signalAt(-1)).toEqual(signalAt(31));
  });
});

describe('mock metrics', () => {
  it('interpolates metrics and clamps seeks to the scenario duration', () => {
    expect(metricAt(experimentScenario, 'delay', 225)).toBeCloseTo(22.7);
    expect(metricAt(experimentScenario, 'delay', -10)).toBe(experimentScenario.series[0].delay);
    expect(metricAt(experimentScenario, 'delay', 9999)).toBe(experimentScenario.metrics.delay);
  });

  it('produces finite in-bounds chart points', () => {
    const points = chartPoints(experimentScenario.series, 'delay', 600, 180);
    expect(points).toHaveLength(experimentScenario.series.length);
    expect(points.every((point) => Number.isFinite(point.x) && Number.isFinite(point.y))).toBe(true);
    expect(points.every((point) => point.y >= 0 && point.y <= 180)).toBe(true);
  });

  it('formats clock and metric values consistently', () => {
    expect(formatClock(125.9)).toBe('02:05');
    expect(formatMetric('reliability', 0.86)).toBe('86%');
    expect(formatMetric('throughput', 947)).toBe('947');
  });
});
