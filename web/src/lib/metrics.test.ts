import { describe, expect, it } from 'vitest';
import { baselineScenario, experimentScenario } from '../data/scenarioFixtures';
import { BIKE_LANE_WIDTH_M, BUS_LANE_WIDTH_M, roadWidthM } from './crossSection';
import { chartPoints, metricAt } from './metrics';
import { formatClock, formatMetric } from './format';

describe('design cross-section', () => {
  it('derives road width from both directions and optional facilities', () => {
    expect(roadWidthM(baselineScenario.crossSection)).toBe(14);
    expect(roadWidthM(experimentScenario.crossSection)).toBeCloseTo(
      experimentScenario.crossSection.lanesPerDirection * experimentScenario.crossSection.laneWidthM * 2 +
        BUS_LANE_WIDTH_M * 2 +
        BIKE_LANE_WIDTH_M * 2,
    );
  });
});

describe('illustrative metric series', () => {
  it('interpolates metrics and clamps seeks to the scenario duration', () => {
    expect(metricAt(experimentScenario, 'delay', 225)).toBeCloseTo(22.7);
    expect(metricAt(experimentScenario, 'delay', -10)).toBe(experimentScenario.series[0].delay);
    expect(metricAt(experimentScenario, 'delay', 9_999)).toBe(experimentScenario.metrics.delay);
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
