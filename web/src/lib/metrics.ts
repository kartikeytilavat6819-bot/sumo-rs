import type { MetricKey, MetricPoint, ScenarioPreset } from '../types';

export function metricAt(scenario: ScenarioPreset, metric: MetricKey, timeSeconds: number): number {
  const series = scenario.series;
  const boundedTime = Math.max(0, Math.min(timeSeconds, scenario.durationSeconds));
  for (let index = 1; index < series.length; index += 1) {
    const right = series[index];
    const left = series[index - 1];
    if (boundedTime <= right.timeSeconds) {
      const span = right.timeSeconds - left.timeSeconds;
      const fraction = span === 0 ? 0 : (boundedTime - left.timeSeconds) / span;
      return left[metric] + (right[metric] - left[metric]) * fraction;
    }
  }
  return series[series.length - 1][metric];
}

export function metricDomain(series: MetricPoint[][], metric: MetricKey) {
  const values = series.flatMap((points) => points.map((point) => point[metric]));
  const minimum = Math.min(...values);
  const maximum = Math.max(...values);
  const padding = Math.max((maximum - minimum) * 0.15, metric === 'reliability' ? 0.02 : 1);
  return { low: minimum - padding, high: maximum + padding };
}

export function chartPoints(
  series: MetricPoint[],
  metric: MetricKey,
  width: number,
  height: number,
  domain = metricDomain([series], metric),
) {
  const lastTime = series[series.length - 1].timeSeconds;
  return series.map((point) => ({
    x: (point.timeSeconds / lastTime) * width,
    y: height - ((point[metric] - domain.low) / (domain.high - domain.low)) * height,
  }));
}
