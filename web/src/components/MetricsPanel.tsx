import { useState } from 'react';
import type { MetricKey } from '../types';
import { formatClock, formatDelta, formatMetric, metricUnit, METRIC_LABELS } from '../lib/format';
import { binTimeDomain, chartPoints, metricDomain } from '../lib/metrics';
import {
  RESULT_METRICS,
  changeIsBetter,
  compareResults,
  comparisonHeadline,
  formatPercent,
  percentChange,
  type ResultsDocument,
  type MetricRow,
} from '../lib/results';
import { Icon } from './Icon';

interface MetricsPanelProps {
  /** Results of the run being shown; null before any bridge step arrives. */
  results: ResultsDocument | null;
  /** Immutable preserved baseline, or null when none was captured. */
  baseline: ResultsDocument | null;
  isBaselineView: boolean;
  onCaptureBaseline: () => void;
  /** Design revision the shown results came from; null when unknown. */
  resultsRevision?: number | null;
  baselineRevision?: number | null;
  /** The design was edited after the shown run: its numbers describe an older design. */
  stale?: boolean;
  /** Freezing is allowed only for a finished, current run; otherwise this says why not. */
  freezeBlockedReason?: string | null;
  /** Whether baseline and experiment ran the same demand; null when there is no baseline. */
  sameDemand?: boolean | null;
}

const CHART_WIDTH = 640;
const CHART_HEIGHT = 150;

function plural(count: number, word: string): string {
  return `${count} ${word}${count === 1 ? '' : 's'}`;
}

/** Run details: the identity a reviewer needs, kept out of the headline. */
function identityLabel(results: ResultsDocument): string {
  const { run } = results;
  const parts = [plural(run.recordedSteps, 'step')];
  if (run.seed !== null) parts.push(`seed ${run.seed}`);
  if (run.scenarioHash !== null) parts.push(`scenario ${run.scenarioHash.slice(0, 12)}`);
  if (run.stepMs > 0) parts.push(`${run.stepMs} ms steps`);
  parts.push(run.complete ? 'run finished' : 'recording');
  return parts.join(' · ');
}

function simulatedSeconds(results: ResultsDocument): number {
  return Math.max(0, (results.run.endMs - results.run.beginMs) / 1000);
}

function revisionLabel(revision: number | null | undefined): string {
  return revision === null || revision === undefined ? 'rev ?' : `rev ${revision}`;
}

/** A row with no samples is "Not measured", never a zero that reads as a measurement. */
function measuredValue(row: MetricRow | undefined): number | null {
  if (!row || row.sampleSize === 0) return null;
  return row.value;
}

/** "Results · rev 3 vs baseline rev 1 · same seed 42 · 10:00 simulated". */
function headerLabel(
  results: ResultsDocument,
  baseline: ResultsDocument | null,
  isBaselineView: boolean,
  resultsRevision: number | null | undefined,
  baselineRevision: number | null | undefined,
): string {
  if (isBaselineView) {
    return `Baseline · ${revisionLabel(baselineRevision)} · frozen · ${formatClock(simulatedSeconds(results))} simulated`;
  }
  const parts = [`Results · ${revisionLabel(resultsRevision)}`];
  if (baseline !== null) parts[0] += ` vs baseline ${revisionLabel(baselineRevision)}`;
  const seed = results.run.seed;
  if (seed !== null) {
    parts.push(baseline !== null && baseline.run.seed === seed ? `same seed ${seed}` : `seed ${seed}`);
  }
  parts.push(`${formatClock(simulatedSeconds(results))} simulated`);
  return parts.join(' · ');
}

export function MetricsPanel({
  results,
  baseline,
  isBaselineView,
  onCaptureBaseline,
  resultsRevision = null,
  baselineRevision = null,
  stale = false,
  freezeBlockedReason = null,
  sameDemand = null,
}: MetricsPanelProps) {
  const [selectedMetric, setSelectedMetric] = useState<MetricKey>('delay');
  const comparison =
    results !== null && baseline !== null && !isBaselineView ? compareResults(baseline, results) : null;
  const series = [baseline?.bins ?? [], results?.bins ?? []].filter((bins) => bins.length > 0);
  const domain = metricDomain(series, selectedMetric);
  const timeDomain = binTimeDomain(series);
  const toPath = (points: { x: number; y: number }[]) =>
    points
      .map((point, index) => `${index === 0 ? 'M' : 'L'}${point.x.toFixed(2)},${point.y.toFixed(2)}`)
      .join(' ');
  const baselinePoints = baseline ? chartPoints(baseline.bins, selectedMetric, CHART_WIDTH, CHART_HEIGHT, domain, timeDomain) : [];
  const resultsPoints = results ? chartPoints(results.bins, selectedMetric, CHART_WIDTH, CHART_HEIGHT, domain, timeDomain) : [];
  // A handful of bins is not a curve: points, and no shaded area that implies coverage.
  const sparse = resultsPoints.length > 0 && resultsPoints.length < 10;
  const areaPath =
    resultsPoints.length > 0 && !sparse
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
          {results && (
            <details className="run-details">
              <summary>Run details</summary>
              <span className="mock-label derived-label">
                <span /> {identityLabel(results)}
              </span>
            </details>
          )}
          {!isBaselineView && (
            <button
              type="button"
              className="button secondary"
              onClick={onCaptureBaseline}
              disabled={results === null || results.run.recordedSteps === 0 || freezeBlockedReason !== null}
              title={freezeBlockedReason ?? undefined}
            >
              <Icon name="shield" size={14} /> Freeze as baseline
            </button>
          )}
          {!isBaselineView && freezeBlockedReason !== null && results !== null && (
            <span className="fine-print">{freezeBlockedReason}</span>
          )}
        </div>
      </div>

      {results === null ? (
        <p className="metric-empty" role="status">
          {isBaselineView
            ? 'No baseline yet: run the loaded design, then press "Freeze as baseline".'
            : 'No run yet: press "Run baseline" or "Run experiment" to simulate the design.'}
        </p>
      ) : (
        <>
          <div className={`results-header ${stale ? 'stale' : ''}`}>
            <p className="eyebrow">
              {headerLabel(results, baseline, isBaselineView, resultsRevision, baselineRevision)}
              {!results.run.complete && <span className="live-tag"> · live, still running</span>}
            </p>
            {stale && !isBaselineView && (
              <p className="metric-warning stale-tag" role="status">
                <Icon name="info" size={14} /> Stale: the design changed after this run ({revisionLabel(resultsRevision)}).
                These numbers describe the old design. Run the experiment to update them.
              </p>
            )}
            {!isBaselineView && (
              <p className="results-sentence" aria-live="polite">
                <strong>{comparisonHeadline(comparison)}</strong>
              </p>
            )}
            {comparison !== null && !comparison.comparable && (
              <p className="metric-warning" role="alert">
                <Icon name="info" size={14} /> Not like for like: {comparison.reason}
              </p>
            )}
            {comparison !== null && sameDemand === false && (
              <p className="metric-warning" role="alert">
                <Icon name="info" size={14} /> Not like for like: the experiment ran a different demand than the
                baseline.
              </p>
            )}
          </div>

          <table className="comparison-table">
            <caption className="sr-only">
              {isBaselineView ? 'Baseline metrics' : 'Baseline and experiment metrics with the change'}
            </caption>
            <thead>
              <tr>
                <th scope="col">Metric (unit)</th>
                {!isBaselineView && <th scope="col">Baseline</th>}
                <th scope="col">{isBaselineView ? 'Baseline' : 'Experiment'}</th>
                {!isBaselineView && <th scope="col">Change{baseline === null ? ' · no baseline yet' : ''}</th>}
                <th scope="col">n{isBaselineView ? '' : ' (B / E)'}</th>
              </tr>
            </thead>
            <tbody>
              {RESULT_METRICS.map((metric) => {
                const row = results.summary.find((entry) => entry.metric === metric);
                const baseRow = baseline?.summary.find((entry) => entry.metric === metric);
                const compared = comparison?.metrics.find((entry) => entry.metric === metric) ?? null;
                const delta = compared?.delta ?? null;
                const percent = compared ? percentChange(compared) : null;
                const better = changeIsBetter(metric, delta);
                const changeText =
                  baseline === null
                    ? '—'
                    : delta === null
                      ? 'not measured in both'
                      : `${formatDelta(metric, delta)}${percent === null ? '' : ` (${formatPercent(percent)})`}${better === null ? '' : better ? ', better' : ', worse'}`;
                return (
                  <tr key={metric} className={selectedMetric === metric ? 'selected' : undefined}>
                    <th scope="row">
                      <button
                        type="button"
                        className="link-button"
                        onClick={() => setSelectedMetric(metric)}
                        aria-pressed={selectedMetric === metric}
                      >
                        {METRIC_LABELS[metric]} ({metricUnit(metric)}){selectedMetric === metric ? ' ▸ chart' : ''}
                      </button>
                    </th>
                    {!isBaselineView && (
                      <td>{baseline ? formatMetric(metric, measuredValue(baseRow)) : '-'}</td>
                    )}
                    <td>{formatMetric(metric, measuredValue(row))}</td>
                    {!isBaselineView && <td>{changeText}</td>}
                    <td>
                      {isBaselineView
                        ? (row?.sampleSize ?? 0)
                        : `${baseline ? (baseRow?.sampleSize ?? 0) : '–'} / ${row?.sampleSize ?? 0}`}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>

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
              {areaPath !== '' && <path d={areaPath} fill="url(#chart-fill)" />}
              {baselinePoints.length > 0 && <path d={toPath(baselinePoints)} className="chart-line-baseline" />}
              {resultsPoints.length > 0 && !sparse && (
                <path d={toPath(resultsPoints)} className="chart-line-scenario" />
              )}
              {sparse &&
                resultsPoints.map((point) => (
                  <circle
                    key={`${point.x},${point.y}`}
                    cx={point.x}
                    cy={point.y}
                    r="3.5"
                    className="chart-point"
                  />
                ))}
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
            <Icon name="info" size={14} /> Derived from the recorded simulation steps and lane speed limits; no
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
