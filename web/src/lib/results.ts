/**
 * Bridge-derived results document (v1).
 *
 * Every number is aggregated from the recorded `Snapshot` stream the bridge
 * actually published (`crates/sumo_api`) plus the lane speed limits of the
 * scene frame. Nothing here is a fixture, nothing is re-simulated, and a value
 * that cannot be derived is `null` — "not available" — never zero.
 *
 * Metric definitions follow docs/product/MVP_SPEC.md section 7:
 * - `queue`: vehicles at or below the halting threshold (TraCI's 0.1 m/s),
 *   maximum per bin, summed over all lanes.
 * - `delay`: time lost against the lane speed limit, the SUMO `timeLoss`
 *   analogue, seconds per tracked vehicle.
 * - `throughput`: vehicles that left the network, per hour of recorded run.
 * - `travelTime`: first-to-last observed time of vehicles that left the
 *   network, seconds per vehicle.
 * - `busDelay`: `delay` restricted to bus vehicle types.
 * - signals: last phase/state plus green/amber/red seconds per traffic light.
 *
 * Metric rows are ordered by `RESULT_METRICS` and signals by id, so the same
 * recordings always serialize identically.
 */
import type { MetricKey } from '../types';
import { METRIC_LABELS, formatMetric, metricDirection, metricUnit } from './format';
import type { NetworkScene } from './netScene';
import type { Snapshot } from './timeline';

export const RESULTS_SCHEMA_VERSION = 1;

/** Bin width of the live view; the MVP report bins the same rows at 15 min. */
export const RESULT_BIN_MS = 60_000;

/** TraCI/SOMO halting speed: a vehicle at or below this counts as queued. */
export const HALT_SPEED_MPS = 0.1;

export const RESULT_METRICS: readonly MetricKey[] = ['queue', 'delay', 'throughput', 'travelTime', 'busDelay'];

/** Run identity: what has to match before two result sets are comparable. */
export interface RunIdentity {
  /** Canonical scenario hash from the bridge, when it compiled a scenario. */
  scenarioHash: string | null;
  seed: number | null;
  beginMs: number;
  endMs: number;
  stepMs: number;
  recordedSteps: number;
  /** True when the bridge reported the run finished, not just a truncated stream. */
  complete: boolean;
}

export interface MetricRow {
  metric: MetricKey;
  value: number | null;
  unit: string;
  sampleSize: number;
}

export interface MetricBin {
  startMs: number;
  endMs: number;
  values: Partial<Record<MetricKey, number>>;
}

export interface SignalResult {
  id: string;
  phaseIndex: number;
  phaseName: string;
  /** Last recorded state string, verbatim (one symbol per controlled link). */
  state: string;
  greenSeconds: number;
  amberSeconds: number;
  redSeconds: number;
}

export interface ResultsDocument {
  schemaVersion: number;
  run: RunIdentity;
  bins: MetricBin[];
  summary: MetricRow[];
  signals: SignalResult[];
  /** Derivation caveats shown next to the numbers. */
  notes: string[];
}

export interface DeriveOptions {
  binMs?: number;
  /** Fields taken from the bridge status frame; the rest are derived. */
  run?: Partial<RunIdentity>;
}

interface VehicleTrack {
  firstMs: number;
  lastMs: number;
  lossS: number;
  lossSamples: number;
  bus: boolean;
}

interface BinAccumulator {
  haltingMax: number;
  lossS: number;
  lossVehicles: Set<string>;
  busLossS: number;
  busVehicles: Set<string>;
  arrivals: number;
  travelTimesS: number[];
}

function emptyBin(): BinAccumulator {
  return {
    haltingMax: 0,
    lossS: 0,
    lossVehicles: new Set(),
    busLossS: 0,
    busVehicles: new Set(),
    arrivals: 0,
    travelTimesS: [],
  };
}

function isBus(typeId: string): boolean {
  return /bus/i.test(typeId);
}

/** Lane speed limit by lane id; the delay baseline. */
export function laneSpeedLimits(scene: NetworkScene | null): Map<string, number> {
  const limits = new Map<string, number>();
  for (const lane of scene?.lanes ?? []) {
    if (lane.speedMps !== null && lane.speedMps > 0) limits.set(lane.id, lane.speedMps);
  }
  return limits;
}

/** Green wins over amber wins over red when one light controls several links. */
export function signalColour(state: string): 'green' | 'amber' | 'red' {
  if (/[Gg]/.test(state)) return 'green';
  if (/[yY]/.test(state)) return 'amber';
  return 'red';
}

function mean(values: number[]): number | null {
  if (values.length === 0) return null;
  return values.reduce((total, value) => total + value, 0) / values.length;
}

function ratio(numerator: number, denominator: number): number | null {
  return denominator > 0 ? numerator / denominator : null;
}

/** Aggregate one recording into a results document. */
export function deriveResults(
  frames: Snapshot[],
  scene: NetworkScene | null,
  options: DeriveOptions = {},
): ResultsDocument {
  const binMs = options.binMs !== undefined && options.binMs > 0 ? options.binMs : RESULT_BIN_MS;
  const limits = laneSpeedLimits(scene);
  const notes: string[] = [];
  if (scene === null) {
    notes.push('Delay not available: no network scene, so lane speed limits are unknown.');
  } else if (limits.size === 0) {
    notes.push('Delay not available: the scene carries no lane speed limits.');
  }

  const tracks = new Map<string, VehicleTrack>();
  const accumulators = new Map<number, BinAccumulator>();
  const firstMs = frames.length === 0 ? 0 : frames[0].simTimeMs;
  const lastMs = frames.length === 0 ? 0 : frames[frames.length - 1].simTimeMs;
  // Bins align to the run start when the status frame gave it, so the same
  // window boundaries hold even if the first recorded step is one step late.
  const originMs = options.run?.beginMs ?? firstMs;

  const binFor = (timeMs: number): BinAccumulator => {
    const index = Math.floor((timeMs - originMs) / binMs);
    let accumulator = accumulators.get(index);
    if (accumulator === undefined) {
      accumulator = emptyBin();
      accumulators.set(index, accumulator);
    }
    return accumulator;
  };

  for (let index = 0; index < frames.length; index += 1) {
    const frame = frames[index];
    const bin = binFor(frame.simTimeMs);
    let halting = 0;
    for (const vehicle of frame.vehicles) {
      if (vehicle.speedMps <= HALT_SPEED_MPS) halting += 1;
    }
    bin.haltingMax = Math.max(bin.haltingMax, halting);

    const dtS = index === 0 ? 0 : (frame.simTimeMs - frames[index - 1].simTimeMs) / 1000;
    for (const vehicle of frame.vehicles) {
      let track = tracks.get(vehicle.id);
      if (track === undefined) {
        track = {
          firstMs: frame.simTimeMs,
          lastMs: frame.simTimeMs,
          lossS: 0,
          lossSamples: 0,
          bus: isBus(vehicle.typeId),
        };
        tracks.set(vehicle.id, track);
      }
      track.lastMs = frame.simTimeMs;
      if (dtS <= 0) continue;
      const limit = limits.get(vehicle.laneId);
      if (limit === undefined || limit <= 0) continue;
      const lost = dtS * Math.max(0, 1 - vehicle.speedMps / limit);
      track.lossS += lost;
      track.lossSamples += 1;
      bin.lossS += lost;
      bin.lossVehicles.add(vehicle.id);
      if (track.bus) {
        bin.busLossS += lost;
        bin.busVehicles.add(vehicle.id);
      }
    }

    if (index > 0) {
      const present = new Set(frame.vehicles.map((vehicle) => vehicle.id));
      for (const vehicle of frames[index - 1].vehicles) {
        if (present.has(vehicle.id)) continue;
        bin.arrivals += 1;
        const track = tracks.get(vehicle.id);
        if (track !== undefined) bin.travelTimesS.push((frame.simTimeMs - track.firstMs) / 1000);
      }
    }
  }

  const binIndexes = [...accumulators.keys()].sort((left, right) => left - right);
  const bins: MetricBin[] = binIndexes.map((binIndex) => {
    const accumulator = accumulators.get(binIndex) as BinAccumulator;
    const startMs = originMs + binIndex * binMs;
    // Fixed windows: a bin is [start, start + binMs) even when the recording
    // stops inside it, so per-hour scaling always uses the same span.
    const endMs = startMs + binMs;
    const spanS = binMs / 1000;
    const values: Partial<Record<MetricKey, number>> = { queue: accumulator.haltingMax };
    const delay = ratio(accumulator.lossS, accumulator.lossVehicles.size);
    if (delay !== null) values.delay = delay;
    const throughput = (accumulator.arrivals * 3600) / spanS;
    values.throughput = throughput;
    const travelTime = mean(accumulator.travelTimesS);
    if (travelTime !== null) values.travelTime = travelTime;
    const busDelay = ratio(accumulator.busLossS, accumulator.busVehicles.size);
    if (busDelay !== null) values.busDelay = busDelay;
    return { startMs, endMs, values };
  });

  const all = [...accumulators.values()];
  const tracked = [...tracks.values()];
  const totalLoss = tracked.reduce((total, track) => total + track.lossS, 0);
  const sampledVehicles = tracked.filter((track) => track.lossSamples > 0).length;
  const busTracks = tracked.filter((track) => track.bus && track.lossSamples > 0);
  const busLoss = busTracks.reduce((total, track) => total + track.lossS, 0);
  const arrivals = all.reduce((total, bin) => total + bin.arrivals, 0);
  const travelTimes = all.flatMap((bin) => bin.travelTimesS);
  const recordedS = (lastMs - firstMs) / 1000;

  const summary: MetricRow[] = RESULT_METRICS.map((metric) => {
    let value: number | null = null;
    let sampleSize = 0;
    if (metric === 'queue') {
      value = frames.length === 0 ? null : Math.max(...bins.map((bin) => bin.values.queue ?? 0));
      sampleSize = frames.length;
    } else if (metric === 'delay') {
      value = ratio(totalLoss, sampledVehicles);
      sampleSize = sampledVehicles;
    } else if (metric === 'throughput') {
      value = recordedS > 0 ? (arrivals * 3600) / recordedS : null;
      sampleSize = arrivals;
    } else if (metric === 'travelTime') {
      value = mean(travelTimes);
      sampleSize = travelTimes.length;
    } else {
      value = ratio(busLoss, busTracks.length);
      sampleSize = busTracks.length;
    }
    return { metric, value, unit: metricUnit(metric), sampleSize };
  });

  return {
    schemaVersion: RESULTS_SCHEMA_VERSION,
    run: {
      scenarioHash: options.run?.scenarioHash ?? null,
      seed: options.run?.seed ?? null,
      beginMs: options.run?.beginMs ?? firstMs,
      endMs: options.run?.endMs ?? lastMs,
      stepMs: options.run?.stepMs ?? 0,
      recordedSteps: frames.length,
      complete: options.run?.complete ?? false,
    },
    bins,
    summary,
    signals: summarizeSignals(frames),
    notes,
  };
}

/** Green/amber/red seconds per light, using the state in effect each interval. */
function summarizeSignals(frames: Snapshot[]): SignalResult[] {
  const byId = new Map<string, SignalResult>();
  for (const frame of frames) {
    for (const light of frame.trafficLights) {
      const existing = byId.get(light.id);
      if (existing === undefined) {
        byId.set(light.id, {
          id: light.id,
          phaseIndex: light.phaseIndex,
          phaseName: light.phaseName,
          state: light.state,
          greenSeconds: 0,
          amberSeconds: 0,
          redSeconds: 0,
        });
      }
    }
  }

  for (let index = 0; index + 1 < frames.length; index += 1) {
    const frame = frames[index];
    const dtS = (frames[index + 1].simTimeMs - frame.simTimeMs) / 1000;
    for (const light of frame.trafficLights) {
      const result = byId.get(light.id);
      if (result === undefined) continue;
      const colour = signalColour(light.state);
      if (colour === 'green') result.greenSeconds += dtS;
      else if (colour === 'amber') result.amberSeconds += dtS;
      else result.redSeconds += dtS;
    }
  }

  for (const frame of frames) {
    for (const light of frame.trafficLights) {
      const result = byId.get(light.id);
      if (result === undefined) continue;
      result.phaseIndex = light.phaseIndex;
      result.phaseName = light.phaseName;
      result.state = light.state;
    }
  }

  return [...byId.values()].sort((left, right) => (left.id < right.id ? -1 : left.id > right.id ? 1 : 0));
}

/** Signed metric delta between a preserved baseline and a candidate run. */
export interface MetricComparison {
  metric: MetricKey;
  unit: string;
  baseline: number | null;
  experiment: number | null;
  /** Null when either side is not available; a missing value is never zero. */
  delta: number | null;
}

export interface Comparison {
  metrics: MetricComparison[];
  comparable: boolean;
  /** Why the two runs are not like-for-like, or null. */
  reason: string | null;
}

export function compareResults(baseline: ResultsDocument, experiment: ResultsDocument): Comparison {
  const metrics = RESULT_METRICS.map((metric) => {
    const base = baseline.summary.find((row) => row.metric === metric);
    const candidate = experiment.summary.find((row) => row.metric === metric);
    const baseValue = base?.value ?? null;
    const candidateValue = candidate?.value ?? null;
    const delta = baseValue === null || candidateValue === null ? null : candidateValue - baseValue;
    return {
      metric,
      unit: candidate?.unit ?? base?.unit ?? '',
      baseline: baseValue,
      experiment: candidateValue,
      delta: delta === 0 ? 0 : delta,
    };
  });

  let reason: string | null = null;
  if (baseline.run.recordedSteps === 0 || experiment.run.recordedSteps === 0) {
    reason = 'One run has no recorded steps.';
  } else if (baseline.run.stepMs !== experiment.run.stepMs) {
    reason = `Different step length (${baseline.run.stepMs} ms vs ${experiment.run.stepMs} ms).`;
  } else if (baseline.run.seed !== null && experiment.run.seed !== null && baseline.run.seed !== experiment.run.seed) {
    reason = `Different random seed (${baseline.run.seed} vs ${experiment.run.seed}).`;
  } else {
    // A run frozen mid-stream is comparable only against a run of about the same simulated length.
    const baseSpan = baseline.run.recordedSteps * baseline.run.stepMs;
    const experimentSpan = experiment.run.recordedSteps * experiment.run.stepMs;
    const longer = Math.max(baseSpan, experimentSpan);
    if (longer > 0 && Math.abs(baseSpan - experimentSpan) > Math.max(1000, longer * 0.1)) {
      reason = `Different simulated span (${Math.round(baseSpan / 1000)} s vs ${Math.round(experimentSpan / 1000)} s).`;
    }
  }

  return { metrics, comparable: reason === null, reason };
}

function deepFreeze<T>(value: T): T {
  if (value !== null && typeof value === 'object' && !Object.isFrozen(value)) {
    Object.freeze(value);
    for (const entry of Object.values(value as Record<string, unknown>)) deepFreeze(entry);
  }
  return value;
}

/**
 * Preserve a run as a read-only baseline. The returned document is a frozen
 * copy: later edits, runs, or experiments cannot retarget or mutate it.
 */
export function captureBaseline(results: ResultsDocument): ResultsDocument {
  return deepFreeze(structuredClone(results));
}

/** Signed change as a share of the baseline, in percent; null when it cannot be computed. */
export function percentChange(row: MetricComparison): number | null {
  if (row.delta === null || row.baseline === null || row.baseline === 0) return null;
  return (row.delta / Math.abs(row.baseline)) * 100;
}

/** "+6%", "−24%", or "<1%" for a change that rounds to zero. */
export function formatPercent(percent: number): string {
  if (Math.abs(percent) < 0.5) return '<1%';
  return `${percent > 0 ? '+' : '−'}${Math.abs(percent).toFixed(0)}%`;
}

/** Whether a change helps: lower delay/queue/time is better, higher throughput is better. */
export function changeIsBetter(metric: MetricKey, delta: number | null): boolean | null {
  if (delta === null || delta === 0) return null;
  return metricDirection(metric) === 'lower' ? delta < 0 : delta > 0;
}

/**
 * One generated sentence: the metric with the largest relative change, signed,
 * with unit and percent. Never typed copy; missing data says so.
 */
export function comparisonHeadline(comparison: Comparison | null): string {
  if (comparison === null) return 'No baseline yet: freeze one to compare.';
  const measured = comparison.metrics.filter((row) => row.delta !== null);
  if (measured.length === 0) return 'No metric was measured in both runs yet.';
  const weight = (row: MetricComparison) => {
    const percent = percentChange(row);
    if (percent !== null) return Math.abs(percent);
    return row.delta === 0 ? 0 : Number.POSITIVE_INFINITY;
  };
  // determinism: ties keep RESULT_METRICS order (first wins).
  const top = measured.reduce((best, row) => (weight(row) > weight(best) ? row : best));
  if (top.delta === 0) return 'No metric changed against the baseline.';
  const delta = top.delta as number;
  const percent = percentChange(top);
  const better = changeIsBetter(top.metric, delta);
  return (
    `${METRIC_LABELS[top.metric]} ${delta > 0 ? 'rose' : 'fell'} ${formatMetric(top.metric, Math.abs(delta))} ` +
    `${top.unit}${percent === null ? '' : ` (${formatPercent(percent)})`}` +
    `${better === null ? '' : better ? ', better' : ', worse'}.`
  );
}
