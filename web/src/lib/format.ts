import type { MetricKey } from '../types';

export const METRIC_LABELS: Record<MetricKey, string> = {
  delay: 'Average delay',
  throughput: 'Throughput',
  reliability: 'Bus reliability',
  queue: 'Maximum queue',
};

export function formatClock(seconds: number): string {
  const bounded = Math.max(0, Math.floor(seconds));
  const minutes = Math.floor(bounded / 60);
  return `${String(minutes).padStart(2, '0')}:${String(bounded % 60).padStart(2, '0')}`;
}

export function formatMetric(metric: MetricKey, value: number): string {
  if (metric === 'reliability') return `${Math.round(value * 100)}%`;
  if (metric === 'throughput') return `${Math.round(value).toLocaleString('en-US')}`;
  return value.toFixed(1);
}

export function metricUnit(metric: MetricKey): string {
  if (metric === 'delay') return 's / vehicle';
  if (metric === 'throughput') return 'veh / h';
  if (metric === 'reliability') return 'on-time trips';
  return 'vehicles';
}

export function metricDirection(metric: MetricKey): 'lower' | 'higher' {
  return metric === 'delay' || metric === 'queue' ? 'lower' : 'higher';
}
