import { describe, expect, it } from 'vitest';
import type { NetworkScene } from './netScene';
import {
  RESULTS_SCHEMA_VERSION,
  captureBaseline,
  changeIsBetter,
  comparisonHeadline,
  formatPercent,
  percentChange,
  type Comparison,
  type MetricComparison,
  compareResults,
  deriveResults,
  laneSpeedLimits,
} from './results';
import type { Snapshot, SnapshotVehicle } from './timeline';

const SCENE: NetworkScene = {
  lanes: [
    { id: 'a_0', edgeId: 'a', widthM: 3.5, speedMps: 10, shape: [{ x: 0, y: 0 }, { x: 100, y: 0 }], index: 0, edgeFunction: '', allow: '' },
    { id: 'a_1', edgeId: 'a', widthM: 3.5, speedMps: 20, shape: [{ x: 0, y: 0 }, { x: 100, y: 0 }], index: 1, edgeFunction: '', allow: '' },
  ],
  junctions: [],
  signalLinks: [],
  bounds: { minX: 0, minY: 0, maxX: 100, maxY: 0 },
};

function vehicle(id: string, typeId: string, laneId: string, speedMps: number): SnapshotVehicle {
  return { id, typeId, x: 0, y: 0, angleDeg: 90, speedMps, roadId: 'a', laneId, lanePositionM: 0 };
}

function snapshot(simTimeMs: number, vehicles: SnapshotVehicle[], state = 'GGrr'): Snapshot {
  return {
    schemaVersion: 1,
    simTimeMs,
    vehicles,
    trafficLights: [{ id: 'tls', phaseIndex: 0, phaseName: 'NS green', state }],
  };
}

/** Two steps, one second apart: 2 halted vehicles, then 3 halted plus an arrival. */
const FRAMES: Snapshot[] = [
  snapshot(0, [
    vehicle('car', 'passenger', 'a_0', 0),
    vehicle('bus', 'bus', 'a_0', 0),
    vehicle('left', 'passenger', 'a_1', 5),
    vehicle('fast', 'passenger', 'a_1', 20),
  ]),
  snapshot(1_000, [
    vehicle('car', 'passenger', 'a_0', 0),
    vehicle('bus', 'bus', 'a_0', 0),
    vehicle('hold', 'passenger', 'a_0', 0),
    vehicle('fast', 'passenger', 'a_1', 10),
  ]),
];

const BIN_MS = 1_000;

function value(results: ReturnType<typeof deriveResults>, metric: string) {
  return results.summary.find((row) => row.metric === metric)?.value ?? null;
}

describe('bridge-derived results', () => {
  it('derives the documented metrics from recorded steps', () => {
    const results = deriveResults(FRAMES, SCENE, { binMs: BIN_MS });

    expect(results.schemaVersion).toBe(RESULTS_SCHEMA_VERSION);
    expect(results.run.recordedSteps).toBe(2);
    // Max halting vehicles over the two frames.
    expect(value(results, 'queue')).toBe(3);
    // Time loss: car 1.0 s + bus 1.0 s + hold 1.0 s (limit 10, speed 0) + fast 0.5 s (limit 20, speed 10).
    expect(value(results, 'delay')).toBeCloseTo(3.5 / 4, 10);
    expect(value(results, 'busDelay')).toBeCloseTo(1, 10);
    // One vehicle left the network in 1 s of recording.
    expect(value(results, 'throughput')).toBeCloseTo(3_600, 10);
    expect(value(results, 'travelTime')).toBeCloseTo(1, 10);
    expect(results.summary.find((row) => row.metric === 'delay')?.sampleSize).toBe(4);
    expect(results.summary.find((row) => row.metric === 'throughput')?.sampleSize).toBe(1);
  });

  it('bins by time and keeps metric order deterministic', () => {
    const results = deriveResults(FRAMES, SCENE, { binMs: BIN_MS });
    expect(results.bins.map((bin) => [bin.startMs, bin.endMs])).toEqual([
      [0, 1_000],
      [1_000, 2_000],
    ]);
    expect(results.bins[0].values.queue).toBe(2);
    expect(results.bins[1].values.queue).toBe(3);
    expect(results.bins[1].values.delay).toBeCloseTo(3.5 / 4, 10);
    expect(results.bins[1].values.busDelay).toBe(1);
    expect(results.bins[1].values.travelTime).toBe(1);
    expect(results.summary.map((row) => row.metric)).toEqual([
      'queue',
      'delay',
      'throughput',
      'travelTime',
      'busDelay',
    ]);
    // No loss sample in the first bin: the value is absent, not zero.
    expect(results.bins[0].values.delay).toBeUndefined();
    expect(results.bins[0].values.busDelay).toBeUndefined();
  });

  it('summarises signal state and its recorded durations', () => {
    const results = deriveResults(FRAMES, SCENE, { binMs: BIN_MS });
    expect(results.signals).toHaveLength(1);
    const [signal] = results.signals;
    expect(signal.id).toBe('tls');
    expect(signal.state).toBe('GGrr');
    expect(signal.phaseName).toBe('NS green');
    expect(signal.greenSeconds).toBe(1);
    expect(signal.amberSeconds).toBe(0);
    expect(signal.redSeconds).toBe(0);
  });

  it('reports delay as not available without lane speed limits', () => {
    const results = deriveResults(FRAMES, null, { binMs: BIN_MS });
    expect(value(results, 'delay')).toBeNull();
    expect(value(results, 'busDelay')).toBeNull();
    expect(value(results, 'queue')).toBe(3);
    expect(results.notes.join(' ')).toMatch(/no network scene/i);
  });

  it('never invents values before any step is recorded', () => {
    const results = deriveResults([], SCENE);
    expect(results.run.recordedSteps).toBe(0);
    expect(results.bins).toEqual([]);
    expect(results.summary.every((row) => row.value === null)).toBe(true);
  });

  it('uses the bridge run identity when the status frame supplied it', () => {
    const results = deriveResults(FRAMES, SCENE, {
      run: {
        seed: 7,
        scenarioHash: 'abc123',
        beginMs: 0,
        endMs: 600_000,
        stepMs: 1_000,
        complete: true,
      },
    });
    expect(results.run.seed).toBe(7);
    expect(results.run.scenarioHash).toBe('abc123');
    expect(results.run.stepMs).toBe(1_000);
    expect(results.run.complete).toBe(true);
  });

  it('maps lane ids to their speed limits', () => {
    expect([...laneSpeedLimits(SCENE).entries()]).toEqual([
      ['a_0', 10],
      ['a_1', 20],
    ]);
  });
});

describe('baseline comparison', () => {
  const baseline = deriveResults(FRAMES, SCENE, { binMs: BIN_MS, run: { seed: 42, stepMs: 1_000 } });
  const faster = deriveResults(
    [snapshot(0, [vehicle('car', 'passenger', 'a_0', 10), vehicle('bus', 'bus', 'a_0', 10)]),
     snapshot(1_000, [vehicle('car', 'passenger', 'a_0', 10), vehicle('bus', 'bus', 'a_0', 10)])],
    SCENE,
    { binMs: BIN_MS, run: { seed: 42, stepMs: 1_000 } },
  );

  it('reports signed deltas with units', () => {
    const comparison = compareResults(baseline, faster);
    const delay = comparison.metrics.find((metric) => metric.metric === 'delay');
    expect(delay?.baseline).toBeCloseTo(3.5 / 4, 10);
    expect(delay?.experiment).toBe(0);
    expect(delay?.delta).toBeCloseTo(-3.5 / 4, 10);
    expect(delay?.unit).toBe('s / vehicle');
    expect(comparison.comparable).toBe(true);
    expect(comparison.reason).toBeNull();
  });

  it('keeps a missing value missing instead of comparing it to zero', () => {
    const noScene = deriveResults(FRAMES, null, { binMs: BIN_MS, run: { seed: 42, stepMs: 1_000 } });
    const comparison = compareResults(baseline, noScene);
    const delay = comparison.metrics.find((metric) => metric.metric === 'delay');
    expect(delay?.experiment).toBeNull();
    expect(delay?.delta).toBeNull();
  });

  it('flags runs that are not like-for-like', () => {
    const otherSeed = deriveResults(FRAMES, SCENE, { binMs: BIN_MS, run: { seed: 7, stepMs: 1_000 } });
    expect(compareResults(baseline, otherSeed).comparable).toBe(false);
    expect(compareResults(baseline, otherSeed).reason).toContain('seed');

    const otherStep = deriveResults(FRAMES, SCENE, { binMs: BIN_MS, run: { seed: 42, stepMs: 500 } });
    expect(compareResults(baseline, otherStep).reason).toContain('step length');
  });

  it('compares only runs of about the same simulated span', () => {
    const long = deriveResults(
      Array.from({ length: 6 }, (_, index) => snapshot(index * 1_000, [])),
      SCENE,
      { binMs: BIN_MS, run: { seed: 42, stepMs: 1_000 } },
    );
    // 2 s against 5 s: a baseline frozen early cannot be held against a longer run.
    const comparison = compareResults(baseline, long);
    expect(comparison.comparable).toBe(false);
    expect(comparison.reason).toContain('simulated span');
    expect(compareResults(baseline, baseline).comparable).toBe(true);
  });
});

describe('immutable baseline', () => {
  it('freezes the preserved copy so later edits cannot retarget it', () => {
    const captured = captureBaseline(deriveResults(FRAMES, SCENE, { binMs: BIN_MS }));
    const original = captured.summary.find((row) => row.metric === 'queue')?.value;

    expect(Object.isFrozen(captured)).toBe(true);
    expect(Object.isFrozen(captured.summary[0])).toBe(true);
    expect(Object.isFrozen(captured.bins[0].values)).toBe(true);
    expect(() => {
      (captured.summary[0] as { value: number | null }).value = 999;
    }).toThrow();
    expect(captured.summary.find((row) => row.metric === 'queue')?.value).toBe(original);

    // A later derivation is a new document and does not touch the baseline.
    deriveResults(FRAMES, SCENE, { binMs: BIN_MS });
    expect(captured.summary.find((row) => row.metric === 'queue')?.value).toBe(original);
  });
});

describe('comparison headline', () => {
  const row = (metric: MetricComparison['metric'], baseline: number | null, experiment: number | null): MetricComparison => ({
    metric,
    unit: 's / vehicle',
    baseline,
    experiment,
    delta: baseline === null || experiment === null ? null : experiment - baseline,
  });
  const comparison = (metrics: MetricComparison[]): Comparison => ({ metrics, comparable: true, reason: null });

  it('says so when there is no baseline or nothing measured on both sides', () => {
    expect(comparisonHeadline(null)).toBe('No baseline yet: freeze one to compare.');
    expect(comparisonHeadline(comparison([row('delay', null, 3)]))).toBe('No metric was measured in both runs yet.');
    expect(comparisonHeadline(comparison([row('delay', 3, 3)]))).toBe('No metric changed against the baseline.');
  });

  it('names the largest relative change, signed, with unit, percent and direction', () => {
    const text = comparisonHeadline(comparison([row('delay', 100, 106), row('busDelay', 75, 57)]));
    expect(text).toBe('Bus delay fell 18.0 s / vehicle (−24%), better.');
    expect(percentChange(row('delay', 100, 106))).toBeCloseTo(6, 10);
    expect(changeIsBetter('throughput', 5)).toBe(true);
    expect(changeIsBetter('queue', 5)).toBe(false);
    expect(changeIsBetter('queue', 0)).toBe(null);
    expect(formatPercent(-0.3)).toBe('<1%');
    expect(formatPercent(5.6)).toBe('+6%');
  });
});
