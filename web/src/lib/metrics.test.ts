import { describe, expect, it } from 'vitest';
import { baselineScenario, experimentScenario } from '../data/scenarioFixtures';
import { BIKE_LANE_WIDTH_M, BUS_LANE_WIDTH_M, bikeBufferM, roadWidthM } from './crossSection';
import { binTimeDomain, chartPoints, metricDomain } from './metrics';
import { formatClock, formatDelta, formatMetric, metricUnit } from './format';
import type { MetricBin } from './results';

function bin(startMs: number, values: MetricBin['values']): MetricBin {
  return { startMs, endMs: startMs + 60_000, values };
}

const BINS: MetricBin[] = [bin(0, { queue: 4, delay: 12 }), bin(60_000, { queue: 6, delay: 18 })];

describe('design cross-section', () => {
  it('derives road width from both directions and optional facilities', () => {
    expect(roadWidthM(baselineScenario.crossSection)).toBe(14);
    expect(roadWidthM(experimentScenario.crossSection)).toBeCloseTo(
      experimentScenario.crossSection.lanesPerDirection * experimentScenario.crossSection.laneWidthM * 2 +
        BUS_LANE_WIDTH_M * 2 +
        (BIKE_LANE_WIDTH_M + bikeBufferM(experimentScenario.crossSection)) * 2,
    );
  });
});

describe('result chart geometry', () => {
  it('produces finite in-bounds chart points for recorded bins', () => {
    const domain = metricDomain([BINS], 'delay');
    const points = chartPoints(BINS, 'delay', 600, 180, domain, binTimeDomain([BINS]));
    expect(points).toHaveLength(BINS.length);
    expect(points.every((point) => Number.isFinite(point.x) && Number.isFinite(point.y))).toBe(true);
    expect(points.every((point) => point.y >= 0 && point.y <= 180)).toBe(true);
  });

  it('skips bins that carry no value for the metric', () => {
    const partial = [bin(0, { queue: 2 }), bin(60_000, {})];
    const domain = metricDomain([partial], 'throughput');
    const points = chartPoints(partial, 'throughput', 600, 180, domain, binTimeDomain([partial]));
    expect(points).toHaveLength(0);
  });

  it('shares one time axis between baseline and candidate bins', () => {
    const candidate = [bin(30_000, { delay: 5 })];
    const timeDomain = binTimeDomain([BINS, candidate]);
    expect(timeDomain).toEqual({ startMs: 0, endMs: 120_000 });
  });
});

describe('metric formatting', () => {
  it('formats clock and metric values consistently', () => {
    expect(formatClock(125.9)).toBe('02:05');
    expect(formatMetric('throughput', 947.4)).toBe('947');
    expect(formatMetric('travelTime', 92.6)).toBe('93');
    expect(formatMetric('delay', 31.64)).toBe('31.6');
    expect(formatMetric('delay', null)).toBe('Not measured');
    expect(formatDelta('delay', -2.5)).toBe('−2.5');
    expect(formatDelta('queue', 3)).toBe('+3.0');
    expect(formatDelta('delay', null)).toBe('not available');
    expect(metricUnit('busDelay')).toBe('s / vehicle');
  });
});
