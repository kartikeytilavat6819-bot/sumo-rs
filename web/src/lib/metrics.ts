import type { MetricKey } from '../types';
import type { MetricBin } from './results';

export interface ChartDomain {
  low: number;
  high: number;
}

export interface TimeDomain {
  startMs: number;
  endMs: number;
}

/** Shared y range over every series, padded so lines do not touch the frame. */
export function metricDomain(series: MetricBin[][], metric: MetricKey): ChartDomain {
  const values = series
    .flatMap((bins) => bins.map((bin) => bin.values[metric]))
    .filter((value): value is number => typeof value === 'number');
  if (values.length === 0) return { low: 0, high: 1 };
  const minimum = Math.min(...values);
  const maximum = Math.max(...values);
  const padding = Math.max((maximum - minimum) * 0.15, metric === 'throughput' ? 10 : 1);
  return { low: minimum - padding, high: maximum + padding };
}

/** Shared x range over every series, so baseline and candidate share a time axis. */
export function binTimeDomain(series: MetricBin[][]): TimeDomain {
  const bins = series.flat();
  if (bins.length === 0) return { startMs: 0, endMs: 0 };
  const startMs = Math.min(...bins.map((bin) => bin.startMs));
  const endMs = Math.max(...bins.map((bin) => bin.endMs));
  return { startMs, endMs: endMs > startMs ? endMs : startMs + 1 };
}

/** Chart points for the bins that carry `metric`, in time order. */
export function chartPoints(
  bins: MetricBin[],
  metric: MetricKey,
  width: number,
  height: number,
  domain: ChartDomain,
  timeDomain: TimeDomain,
) {
  const span = Math.max(1, timeDomain.endMs - timeDomain.startMs);
  return bins
    .filter((bin) => typeof bin.values[metric] === 'number')
    .map((bin) => ({
      x: (((bin.startMs + bin.endMs) / 2 - timeDomain.startMs) / span) * width,
      y:
        height -
        (((bin.values[metric] as number) - domain.low) / Math.max(domain.high - domain.low, 1e-9)) * height,
    }));
}
