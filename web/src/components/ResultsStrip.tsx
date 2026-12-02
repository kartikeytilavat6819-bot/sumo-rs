import type { MetricKey } from '../types';
import { formatDelta, formatMetric, metricUnit, METRIC_LABELS } from '../lib/format';
import {
  changeIsBetter,
  compareResults,
  formatPercent,
  percentChange,
  type MetricRow,
  type ResultsDocument,
} from '../lib/results';
import { Icon } from './Icon';

/** The four numbers that answer "did the design help?", in reading order. */
export const STRIP_METRICS: readonly MetricKey[] = ['delay', 'queue', 'throughput', 'busDelay'];

interface ResultsStripProps {
  /** Results of the view being shown (the frozen baseline in the baseline view). */
  results: ResultsDocument;
  baseline: ResultsDocument | null;
  isBaselineView: boolean;
  /** The design was edited after the shown run. */
  stale?: boolean;
  /** Whether baseline and experiment ran the same demand; null when unknown. */
  sameDemand?: boolean | null;
}

/** Same rule as the metrics panel: n = 0 is "Not measured", never a zero. */
function measuredValue(row: MetricRow | undefined): number | null {
  if (!row || row.sampleSize === 0) return null;
  return row.value;
}

function focusFullResults() {
  const heading = document.getElementById('metrics-heading');
  if (!heading) return;
  // The heading is not focusable by default; -1 lets focus land on it without adding a tab stop.
  if (!heading.hasAttribute('tabindex')) heading.setAttribute('tabindex', '-1');
  heading.scrollIntoView?.({ block: 'start' });
  heading.focus({ preventScroll: true });
}

export function ResultsStrip({ results, baseline, isBaselineView, stale = false, sameDemand = null }: ResultsStripProps) {
  const comparing = baseline !== null && !isBaselineView;
  const comparison = comparing ? compareResults(baseline, results) : null;
  const notLikeForLike = comparison !== null && (!comparison.comparable || sameDemand === false);

  return (
    <section className={`results-strip ${stale && !isBaselineView ? 'stale' : ''}`} aria-labelledby="results-strip-heading">
      <div className="results-strip-head">
        <h2 id="results-strip-heading" className="eyebrow">
          {isBaselineView ? 'Baseline · frozen values' : comparing ? 'Results vs baseline' : 'Results · no baseline'}
          {!results.run.complete && <span className="live-tag"> · live</span>}
        </h2>
        {stale && !isBaselineView && (
          <span className="strip-tag stale-tag" role="status">
            <Icon name="info" size={12} /> Stale: design changed after this run
          </span>
        )}
        {notLikeForLike && (
          <span className="strip-tag" title={comparison?.reason ?? 'Different demand than the baseline.'}>
            <Icon name="info" size={12} /> Not like for like
          </span>
        )}
        <a className="link-button results-strip-link" href="#metrics-heading" onClick={(event) => {
          event.preventDefault();
          focusFullResults();
        }}>
          Full results ↓
        </a>
      </div>
      <dl className="results-strip-cards">
        {STRIP_METRICS.map((metric) => {
          const value = measuredValue(results.summary.find((row) => row.metric === metric));
          const baseValue = comparing ? measuredValue(baseline.summary.find((row) => row.metric === metric)) : null;
          const delta = value === null || baseValue === null ? null : value - baseValue;
          const better = changeIsBetter(metric, delta);
          const percent =
            delta === null ? null : percentChange({ metric, unit: '', baseline: baseValue, experiment: value, delta });
          return (
            <div key={metric} className="results-strip-card">
              <dt>{METRIC_LABELS[metric]}</dt>
              <dd className="results-strip-value">
                {formatMetric(metric, value)}
                {value !== null && <span className="results-strip-unit"> {metricUnit(metric)}</span>}
              </dd>
              {comparing && (
                <dd className={`results-strip-delta ${better === null ? '' : better ? 'better' : 'worse'}`}>
                  {delta === null
                    ? 'not measured in both'
                    : `${formatDelta(metric, delta)}${percent === null ? '' : ` (${formatPercent(percent)})`}${better === null ? '' : better ? ' · better' : ' · worse'}`}
                </dd>
              )}
            </div>
          );
        })}
      </dl>
    </section>
  );
}
