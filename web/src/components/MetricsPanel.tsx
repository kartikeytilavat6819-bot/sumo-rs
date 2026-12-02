import { useState } from 'react';
import type { MetricKey } from '../types';
import { formatClock, formatDelta, formatMetric, metricDirection, metricUnit, METRIC_LABELS } from '../lib/format';
import { binTimeDomain, chartPoints, metricDomain } from '../lib/metrics';
import { RESULT_METRICS, compareResults, type ResultsDocument } from '../lib/results';
import { Icon } from './Icon';

interface MetricsPanelProps {
  /** Results of the run being shown; null before any bridge step arrives. */
  results: ResultsDocument | null;
  /** Immutable preserved baseline, or null when none was captured. */
  baseline: ResultsDocument | null;
  isBaselineView: boolean;
  onCaptureBaseline: () => void;
}

const CHART_WIDTH = 640;
const CHART_HEIGHT = 150;
const SPARSE_BINS = 10;

function identityLabel(results: ResultsDocument): string {
  const { run } = results;
  const parts = [`${run.recordedSteps} steps`];
  if (run.seed !== null) parts.push(`seed ${run.seed}`);
  if (run.scenarioHash !== null) parts.push(`scenario ${run.scenarioHash.slice(0, 12)}`);
  if (run.stepMs > 0) parts.push(`${run.stepMs} ms steps`);
  parts.push(run.complete ? 'run finished' : 'recording');
  return parts.join(' · ');
}

export function MetricsPanel({ results, baseline, isBaselineView, onCaptureBaseline }: MetricsPanelProps) {
  const [selectedMetric, setSelectedMetric] = useState<MetricKey>('delay');
  const comparison = results !== null && baseline !== null ? compareResults(baseline, results) : null;
  const series = [baseline?.bins ?? [], results?.bins ?? []].filter((bins) => bins.length > 0);
  const domain = metricDomain(series, selectedMetric);
  const timeDomain = binTimeDomain(series);
  const toPath = (points: { x: number; y: number }[]) =>
    points
      .map((point, index) => `${index === 0 ? 'M' : 'L'}${point.x.toFixed(2)},${point.y.toFixed(2)}`)
      .join(' ');
  const baselinePoints = baseline ? chartPoints(baseline.bins, selectedMetric, CHART_WIDTH, CHART_HEIGHT, domain, timeDomain) : [];
  const resultsPoints = results ? chartPoints(results.bins, selectedMetric, CHART_WIDTH, CHART_HEIGHT, domain, timeDomain) : [];
  const sparse = resultsPoints.length > 0 && resultsPoints.length < SPARSE_BINS;
  const areaPath =
    resultsPoints.length > 0
      ? `${toPath(resultsPoints)} L${CHART_WIDTH},${CHART_HEIGHT} L0,${CHART_HEIGHT} Z`
      : '';

  return (
    <section className="metrics-section" aria-labelledby="metrics-heading">
      <div className="section-heading">
        <div>
          <span className="eyebrow">Bridge-derived output</span>
          <h2 id="metrics-heading">Network performance</h2>
        </div>
        <div className="metrics-actions">
          <span className="mock-label derived-label">
            <span /> {results ? identityLabel(results) : 'No recorded steps yet'}
          </span>
          {!isBaselineView && (
            <button
              type="button"
              className="button secondary"
              onClick={onCaptureBaseline}
              disabled={results === null || results.run.recordedSteps === 0}
            >
              <Icon name="shield" size={14} /> Use this run as baseline
            </button>
          )}
        </div>
      </div>

      {results === null ? (
        <p className="metric-empty" role="status">
          {isBaselineView
            ? 'Not available: no baseline captured. Run the preserved design and press "Use this run as baseline".'
            : 'Not available: no bridge steps recorded. Start the sidecar with a scenario and let it stream.'}
        </p>
      ) : (
        <>
          <div className="metric-grid">
            {RESULT_METRICS.map((metric) => {
              const row = results.summary.find((entry) => entry.metric === metric);
              const sampleSize = row?.sampleSize ?? 0;
              const delta = comparison?.metrics.find((entry) => entry.metric === metric)?.delta ?? null;
              const improved =
                delta === null ? null : metricDirection(metric) === 'lower' ? delta < 0 : delta > 0;
              const deltaClass = delta === null ? 'neutral' : improved ? 'good' : 'bad';
              const deltaText =
                !baseline || isBaselineView
                  ? isBaselineView
                    ? 'Preserved baseline'
                    : 'No baseline captured'
                  : delta === null
                    ? 'not available vs baseline'
                    : `${formatDelta(metric, delta)} ${metricUnit(metric)} vs baseline`;
              return (
                <button
                  type="button"
                  className={`metric-card ${selectedMetric === metric ? 'selected' : ''}`}
                  key={metric}
                  onClick={() => setSelectedMetric(metric)}
                  aria-pressed={selectedMetric === metric}
                >
                  <span className="metric-title">{METRIC_LABELS[metric]}</span>
                  {/* n = 0 is "not measured", never a zero claim (a printed 0 veh/h reads as gridlock). */}
                  {sampleSize > 0 ? (
                    <span className="metric-value">{formatMetric(metric, row?.value ?? null)}</span>
                  ) : (
                    <span className="metric-value unmeasured">Not measured</span>
                  )}
                  <span className="metric-unit">
                    {metricUnit(metric)} · n={sampleSize}
                  </span>
                  <span className={`metric-delta ${deltaClass}`}>{deltaText}</span>
                </button>
              );
            })}
          </div>

          {comparison !== null && !comparison.comparable && (
            <p className="metric-warning" role="alert">
              <Icon name="info" size={14} /> {comparison.reason}
            </p>
          )}

          <div className="chart-card">
            <div className="chart-heading">
              <div>
                <h3>{METRIC_LABELS[selectedMetric]}</h3>
                <p>
                  {metricUnit(selectedMetric)} · 1-minute bins over the recorded run
                  {baseline ? ' · dashed = preserved baseline' : ''}
                </p>
              </div>
              <div className="chart-legend">
                {baseline && <span><i className="legend-baseline" /> Baseline</span>}
                <span><i className="legend-scenario" /> {isBaselineView ? 'Baseline' : 'Experiment'}</span>
              </div>
            </div>
            <svg
              className="metric-chart"
              viewBox={`0 0 ${CHART_WIDTH} ${CHART_HEIGHT + 34}`}
              role="img"
              aria-labelledby="chart-title chart-description"
            >
              <title id="chart-title">{`${METRIC_LABELS[selectedMetric]} comparison`}</title>
              <desc id="chart-description">
                {baseline
                  ? 'Recorded baseline and experiment values per one-minute bin.'
                  : 'Recorded experiment values per one-minute bin; no baseline captured.'}
              </desc>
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
                    <text x="0" y={y - 5} className="chart-axis-label">
                      {formatMetric(selectedMetric, value)}
                    </text>
                  </g>
                );
              })}
              {/* Too few bins for a trend: draw points, not a filled area. */}
              {sparse && resultsPoints.map((point) => (
                <circle key={`${point.x}-${point.y}`} cx={point.x} cy={point.y} r="4" className="chart-point" />
              ))}
              {!sparse && areaPath !== '' && <path d={areaPath} fill="url(#chart-fill)" />}
              {baselinePoints.length > 0 && <path d={toPath(baselinePoints)} className="chart-line-baseline" />}
              {resultsPoints.length > 0 && <path d={toPath(resultsPoints)} className="chart-line-scenario" />}
              {[0, 1 / 3, 2 / 3, 1].map((fraction) => (
                <text
                  key={fraction}
                  x={fraction * CHART_WIDTH}
                  y={CHART_HEIGHT + 23}
                  textAnchor={fraction === 0 ? 'start' : fraction === 1 ? 'end' : 'middle'}
                  className="chart-axis-label"
                >
                  {formatClock(
                    (timeDomain.startMs + (timeDomain.endMs - timeDomain.startMs) * fraction) / 1000,
                  )}
                </text>
              ))}
            </svg>
          </div>

          {results.signals.length > 0 && (
            <div className="signal-results">
              <span className="eyebrow">Signal state · recorded phases</span>
              <div className="mini-stat-grid">
                {results.signals.map((signal) => {
                  const total = signal.greenSeconds + signal.amberSeconds + signal.redSeconds;
                  const greenShare = total > 0 ? Math.round((signal.greenSeconds / total) * 100) : 0;
                  const colour = /[Gg]/.test(signal.state)
                    ? 'green'
                    : /[yY]/.test(signal.state)
                      ? 'amber'
                      : 'red';
                  return (
                    <div key={signal.id}>
                      <span>
                        <i className={`signal-${colour}`} /> {signal.id}
                      </span>
                      <strong>{signal.state}</strong>
                      <span>
                        {signal.phaseName || `phase ${signal.phaseIndex}`} · some movement green {greenShare}%
                      </span>
                    </div>
                  );
                })}
              </div>
            </div>
          )}

          <p className="fine-print metrics-note">
            <Icon name="info" size={14} /> Derived from the recorded bridge steps and lane speed limits; no
            re-simulation, no compliance determination. Missing values stay not available.
          </p>
          {results.notes.map((note) => (
            <p className="fine-print metrics-note" key={note}>
              <Icon name="info" size={14} /> {note}
            </p>
          ))}
        </>
      )}
    </section>
  );
}
