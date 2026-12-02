import type { MetricKey } from '../types';

export const METRIC_LABELS: Record<MetricKey, string> = {
  queue: 'Maximum queue',
  delay: 'Average delay',
  throughput: 'Throughput',
  travelTime: 'Travel time',
  busDelay: 'Bus delay',
};

export function formatClock(seconds: number): string {
  const bounded = Math.max(0, Math.floor(seconds));
  const minutes = Math.floor(bounded / 60);
  return `${String(minutes).padStart(2, '0')}:${String(bounded % 60).padStart(2, '0')}`;
}

/** A missing value is shown as "not available", never as zero. */
export function formatMetric(metric: MetricKey, value: number | null): string {
  if (value === null || !Number.isFinite(value)) return 'Not measured';
  if (metric === 'throughput') return `${Math.round(value).toLocaleString('en-US')}`;
  if (metric === 'travelTime') return `${Math.round(value)}`;
  return value.toFixed(1);
}

export function formatDelta(metric: MetricKey, value: number | null): string {
  if (value === null || !Number.isFinite(value)) return 'not available';
  const sign = value > 0 ? '+' : value < 0 ? '−' : '';
  return `${sign}${formatMetric(metric, Math.abs(value))}`;
}

export function metricUnit(metric: MetricKey): string {
  if (metric === 'queue') return 'vehicles';
  if (metric === 'throughput') return 'veh / h';
  return 's / vehicle';
}

export function metricDirection(metric: MetricKey): 'lower' | 'higher' {
  return metric === 'throughput' ? 'higher' : 'lower';
}
