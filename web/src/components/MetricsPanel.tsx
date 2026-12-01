import { useState } from 'react';
import type { MetricKey, ScenarioPreset } from '../types';
import { baselineScenario } from '../data/scenarioFixtures';
import { METRIC_LABELS, formatMetric, metricDirection, metricUnit } from '../lib/format';
import { chartPoints, metricAt, metricDomain } from '../lib/metrics';
import { Icon } from './Icon';

interface MetricsPanelProps {
  scenario: ScenarioPreset;
  timeSeconds: number;
  isBaseline: boolean;
}

const METRICS: MetricKey[] = ['delay', 'throughput', 'reliability', 'queue'];
const CHART_WIDTH = 640;
const CHART_HEIGHT = 150;

export function MetricsPanel({ scenario, timeSeconds, isBaseline }: MetricsPanelProps) {
  const [selectedMetric, setSelectedMetric] = useState<MetricKey>('delay');
  const domain = metricDomain([baselineScenario.series, scenario.series], selectedMetric);
  const baselinePoints = chartPoints(baselineScenario.series, selectedMetric, CHART_WIDTH, CHART_HEIGHT, domain);
  const scenarioPoints = chartPoints(scenario.series, selectedMetric, CHART_WIDTH, CHART_HEIGHT, domain);
  const toPath = (points: { x: number; y: number }[]) =>
    points.map((point, index) => `${index === 0 ? 'M' : 'L'}${point.x.toFixed(2)},${point.y.toFixed(2)}`).join(' ');
  const areaPath = `${toPath(scenarioPoints)} L${CHART_WIDTH},${CHART_HEIGHT} L0,${CHART_HEIGHT} Z`;
  const currentX = (timeSeconds / scenario.durationSeconds) * CHART_WIDTH;
  const currentY =
    CHART_HEIGHT -
    ((metricAt(scenario, selectedMetric, timeSeconds) - domain.low) / (domain.high - domain.low)) * CHART_HEIGHT;

  return (
    <section className="metrics-section" aria-labelledby="metrics-heading">
      <div className="section-heading">
        <div>
          <span className="eyebrow">Illustrative output</span>
          <h2 id="metrics-heading">Network performance</h2>
        </div>
        <span className="mock-label"><span /> Illustrative metrics · not SUMO output</span>
      </div>

      <div className="metric-grid">
        {METRICS.map((metric) => {
          const value = metricAt(scenario, metric, timeSeconds);
          const baselineValue = metricAt(baselineScenario, metric, timeSeconds);
          const difference = value - baselineValue;
          const improved = metricDirection(metric) === 'lower' ? difference < 0 : difference > 0;
          const differenceText =
            metric === 'reliability'
              ? `${difference >= 0 ? '+' : ''}${Math.round(difference * 100)} pp`
              : `${difference >= 0 ? '+' : ''}${difference.toFixed(1)}`;
          return (
            <button
              type="button"
              className={`metric-card ${selectedMetric === metric ? 'selected' : ''}`}
              key={metric}
              onClick={() => setSelectedMetric(metric)}
              aria-pressed={selectedMetric === metric}
            >
              <span className="metric-title">{METRIC_LABELS[metric]}</span>
              <span className="metric-value">{formatMetric(metric, value)}</span>
              <span className="metric-unit">{metricUnit(metric)}</span>
              <span className={`metric-delta ${isBaseline ? 'neutral' : improved ? 'good' : 'bad'}`}>
                {isBaseline ? 'Preserved baseline' : `${differenceText} vs baseline`}
              </span>
            </button>
          );
        })}
      </div>

      <div className="chart-card">
        <div className="chart-heading">
          <div>
            <h3>{METRIC_LABELS[selectedMetric]}</h3>
            <p>{metricUnit(selectedMetric)} · illustrative 15-minute series</p>
          </div>
          <div className="chart-legend">
            <span><i className="legend-baseline" /> Baseline</span>
            <span><i className="legend-scenario" /> {isBaseline ? 'Baseline' : 'Experiment'}</span>
          </div>
        </div>
        <svg
          className="metric-chart"
          viewBox={`0 0 ${CHART_WIDTH} ${CHART_HEIGHT + 34}`}
          role="img"
          aria-labelledby="chart-title chart-description"
        >
          <title id="chart-title">{`${METRIC_LABELS[selectedMetric]} comparison`}</title>
          <desc id="chart-description">Illustrative baseline and scenario values over fifteen minutes.</desc>
          <defs>
            <linearGradient id="chart-fill" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="#277b69" stopOpacity="0.2" />
              <stop offset="100%" stopColor="#277b69" stopOpacity="0" />
            </linearGradient>
          </defs>
          {[0, 0.5, 1].map((fraction) => {
            const y = CHART_HEIGHT * fraction;
            const value = domain.high - (domain.high - domain.low) * fraction;
            return (
              <g key={fraction}>
                <line x1="0" y1={y} x2={CHART_WIDTH} y2={y} className="chart-gridline" />
                <text x="0" y={y - 5} className="chart-axis-label">{formatMetric(selectedMetric, value)}</text>
              </g>
            );
          })}
          <path d={areaPath} fill="url(#chart-fill)" />
          <path d={toPath(baselinePoints)} className="chart-line-baseline" />
          <path d={toPath(scenarioPoints)} className="chart-line-scenario" />
          <line x1={currentX} y1="0" x2={currentX} y2={CHART_HEIGHT} className="chart-cursor" />
          <circle cx={currentX} cy={currentY} r="4.5" className="chart-point" />
          {[0, 300, 600, 900].map((seconds) => (
            <text
              key={seconds}
              x={(seconds / scenario.durationSeconds) * CHART_WIDTH}
              y={CHART_HEIGHT + 23}
              textAnchor={seconds === 0 ? 'start' : seconds === scenario.durationSeconds ? 'end' : 'middle'}
              className="chart-axis-label"
            >
              {`${String(seconds / 60).padStart(2, '0')}:00`}
            </text>
          ))}
        </svg>
      </div>
      <p className="fine-print metrics-note">
        <Icon name="info" size={14} /> Fixed illustrative fixtures: the bridge contract has no results document yet, and edits do not rerun a simulation.
      </p>
    </section>
  );
}
