import { useState } from 'react';
import {
  losBand,
  notEvaluatedTotal,
  type DelayQualityModel,
  type StandardsCatalog,
  type StandardsOutcome,
  type StandardsReport,
  type StandardsResult,
} from '../lib/standards';
import { Icon } from './Icon';

type OutcomeFilter = 'attention' | 'all' | StandardsOutcome;

const FILTERS: { id: OutcomeFilter; label: string }[] = [
  { id: 'attention', label: 'Does not meet, warnings, exceptions' },
  { id: 'all', label: 'All rules' },
  { id: 'error', label: 'Does not meet only' },
  { id: 'warning', label: 'Warnings only' },
  { id: 'exception', label: 'Exceptions only' },
  { id: 'pass', label: 'Meets only' },
  { id: 'not_evaluated', label: 'Not evaluated only' },
  { id: 'not_applicable', label: 'Not applicable only' },
];

const OUTCOME_LABEL: Record<StandardsOutcome, string> = {
  pass: 'Meets',
  error: 'Does not meet',
  warning: 'Warning',
  exception: 'Exception',
  not_applicable: 'Not applicable',
  not_evaluated: 'Not evaluated',
};

const OUTCOME_CLASS: Record<StandardsOutcome, string> = {
  pass: 'status-ok',
  error: 'status-error',
  warning: 'status-warn',
  exception: 'status-exception',
  not_applicable: 'status-pending',
  not_evaluated: 'status-pending',
};

/** Worst first, so what needs attention leads every list. */
const OUTCOME_RANK: Record<StandardsOutcome, number> = {
  error: 0,
  warning: 1,
  exception: 2,
  not_evaluated: 3,
  not_applicable: 4,
  pass: 5,
};

/** Shown in place of a count the panel does not know; never 0. */
const UNKNOWN = '—';

/** The run's mean delay row (`MetricRow` from lib/results). */
export interface DelayMeasurement {
  value: number | null;
  sampleSize: number;
}

export interface StandardsPanelProps {
  report?: StandardsReport | null;
  status?: 'idle' | 'loading' | 'ready' | 'error';
  error?: string | null;
  /** Mean delay of the recorded run; LOS is not evaluated without it. */
  delay?: DelayMeasurement | null;
  /** Outcome filter the panel opens with; defaults to the attention group. */
  initialFilter?: OutcomeFilter;
  onReload?: () => void;
}

function matches(result: StandardsResult, filter: OutcomeFilter): boolean {
  if (filter === 'all') return true;
  if (filter === 'attention') {
    return result.outcome === 'error' || result.outcome === 'warning' || result.outcome === 'exception';
  }
  return result.outcome === filter;
}

function displayValue(value: unknown): string {
  if (value === null || value === undefined) return 'not provided';
  if (typeof value === 'string') return value;
  if (typeof value === 'number' || typeof value === 'boolean') return String(value);
  return JSON.stringify(value);
}

/** Planner-facing text for a failed load; the raw error goes behind a disclosure. */
function unavailableMessage(error: string | null): string {
  if (error && /standards_unavailable|Could not reach/.test(error)) {
    return "Standards can't be checked right now: the evaluator isn't connected.";
  }
  return "Standards can't be checked right now.";
}

function notLoadedReason(status: StandardsPanelProps['status']): string {
  if (status === 'loading') return 'Rules loading: evaluating the active scenario…';
  if (status === 'error') return 'Rules not loaded: evaluator not connected.';
  return 'Rules not loaded.';
}

function ResultCard({ result }: { result: StandardsResult }) {
  const { source } = result;
  return (
    <details className="standard-card">
      <summary className="standard-card-heading">
        <span className={`status-badge ${OUTCOME_CLASS[result.outcome]}`}>{OUTCOME_LABEL[result.outcome]}</span>
        <span className="standard-card-title">{result.title}</span>
        <span className="standard-rule-id">{result.ruleId}</span>
      </summary>
      <p className="standard-requirement">{result.requirement}</p>
      <dl>
        <div><dt>Source</dt><dd>{source.publisher} · {source.title}</dd></div>
        <div><dt>Edition</dt><dd>{source.edition}{source.revision ? ` · ${source.revision}` : ''}</dd></div>
        <div><dt>Section</dt><dd>{result.section}{result.locator ? ` · ${result.locator}` : ''}</dd></div>
        <div><dt>Applies when</dt><dd>{result.applicability}</dd></div>
        <div><dt>Severity</dt><dd>{result.severity}</dd></div>
        <div><dt>Outcome</dt><dd>{OUTCOME_LABEL[result.outcome]} — {result.detail}</dd></div>
      </dl>
      <div className="standard-inputs">
        <span className="eyebrow">Scenario inputs</span>
        <ul>
          {result.inputs.map((input) => (
            <li key={input.path}>
              <code>{input.path}</code>
              <span>{displayValue(input.value)}</span>
            </li>
          ))}
          {result.inputs.length === 0 && <li>No scenario field was read.</li>}
        </ul>
      </div>
      <a className="standard-source-link" href={source.url} target="_blank" rel="noreferrer">
        <Icon name="external" size={13} /> Open the cited public source
      </a>
    </details>
  );
}

function CatalogGroup({ catalog, filter }: { catalog: StandardsCatalog; filter: OutcomeFilter }) {
  const shown = catalog.results
    .filter((result) => matches(result, filter))
    .sort((left, right) => OUTCOME_RANK[left.outcome] - OUTCOME_RANK[right.outcome]);
  return (
    <section className="standards-catalog" aria-label={catalog.name}>
      <h3>
        {catalog.name}
        <span className="catalog-version">{catalog.version}</span>
      </h3>
      <p className="catalog-counts">
        {catalog.counts.evaluated} evaluated · {catalog.counts.warning} warning ·{' '}
        {catalog.counts.exception} exception · {notEvaluatedTotal(catalog.counts)} not evaluated
      </p>
      {shown.length === 0 ? (
        <p className="fine-print">No {catalog.name} rule matches this filter.</p>
      ) : (
        <div className="standards-list">
          {shown.map((result) => <ResultCard key={result.ruleId} result={result} />)}
        </div>
      )}
    </section>
  );
}

/** LOS letter only where the evaluator ships a cited threshold and a delay was measured. */
function DelayQuality({
  model,
  delay,
  reportLoaded,
}: {
  model: DelayQualityModel | null;
  delay: DelayMeasurement | null;
  reportLoaded: boolean;
}) {
  const band = losBand(model, delay?.value ?? null);
  let reason: string | null = null;
  if (!reportLoaded) reason = 'Rules not loaded.';
  else if (model === null) reason = 'This evaluator does not provide LOS thresholds.';
  else if (model.bands.length === 0) reason = model.reason ?? 'No published delay threshold applies.';
  else if (delay === null || delay.value === null) reason = 'No delay measured: run the scenario first.';

  return (
    <section className="standards-catalog" aria-label="Delay quality (LOS)">
      <h3>Delay quality (LOS)</h3>
      <div className="status-grid">
        <div>
          <strong>{band ?? UNKNOWN}</strong>
          <span>{band ? `LOS ${band}` : 'Not evaluated'}</span>
          <small>
            {band && delay?.value != null
              ? `${delay.value.toFixed(1)} s/veh mean delay · n=${delay.sampleSize}`
              : reason}
          </small>
        </div>
      </div>
      {model && (
        <>
          <p className="fine-print">
            {model.measure}. {model.caveat}
          </p>
          {model.bands.length > 0 && (
            <p className="catalog-counts">
              {model.bands
                .map((entry) => (entry.maxDelayS === null ? `${entry.band} above` : `${entry.band} ≤ ${entry.maxDelayS} s`))
                .join(' · ')}
            </p>
          )}
          <a className="standard-source-link" href={model.source.url} target="_blank" rel="noreferrer">
            <Icon name="external" size={13} /> {model.source.publisher} · {model.source.title} · {model.section}
          </a>
        </>
      )}
    </section>
  );
}

export function StandardsPanel({
  report = null,
  status = 'idle',
  error = null,
  delay = null,
  initialFilter = 'attention',
  onReload,
}: StandardsPanelProps) {
  const [filter, setFilter] = useState<OutcomeFilter>(initialFilter);
  const counts = report?.counts ?? null;
  const show = (value: number | undefined) => (value === undefined ? UNKNOWN : String(value));
  const notEvaluated = counts ? notEvaluatedTotal(counts) : undefined;
  const ruleTotal = report ? report.catalogs.reduce((sum, catalog) => sum + catalog.results.length, 0) : 0;

  return (
    <div className="panel-stack">
      <div className="panel-intro">
        <span className="eyebrow">Massachusetts standards</span>
        <h2>Standards</h2>
        <p>
          {report
            ? `${report.scenario.name} · revision ${report.scenario.revision} · ${ruleTotal} rules`
            : notLoadedReason(status)}
        </p>
        <p>
          {counts
            ? `${counts.evaluated} rules evaluated, ${notEvaluated} not evaluated. Not a compliance determination.`
            : 'Not a compliance determination.'}
        </p>
      </div>

      {status === 'error' && (
        <div className="notice" role="alert">
          <Icon name="info" size={14} />
          <span>{unavailableMessage(error)}</span>
          {error && (
            <details>
              <summary>Technical details</summary>
              <code>{error}</code>
            </details>
          )}
        </div>
      )}

      <div className="status-grid" aria-label="Standards evaluation summary">
        <div>
          <strong>{show(counts?.evaluated)}</strong>
          <span>Evaluated</span>
          <small>
            {counts ? `${counts.passed} meet · ${counts.error} do not meet` : notLoadedReason(status)}
          </small>
        </div>
        <div><strong>{show(counts?.warning)}</strong><span>Warnings</span></div>
        <div><strong>{show(counts?.exception)}</strong><span>Exceptions</span></div>
        <div>
          <strong>{show(notEvaluated)}</strong>
          <span>Not evaluated</span>
          {counts && <small>{counts.notApplicable} not applicable · {counts.notEvaluated} no data</small>}
        </div>
      </div>

      <DelayQuality model={report?.delayQuality ?? null} delay={delay} reportLoaded={report !== null} />

      {report && (
        <>
          <div className="standards-controls">
            <label className="field-heading" htmlFor="standards-filter">Show</label>
            <select
              id="standards-filter"
              value={filter}
              onChange={(event) => setFilter(event.target.value as OutcomeFilter)}
            >
              {FILTERS.map((option) => (
                <option key={option.id} value={option.id}>{option.label}</option>
              ))}
            </select>
            {onReload && (
              <button type="button" className="button secondary" onClick={onReload}>
                <Icon name="reset" size={14} /> Re-evaluate
              </button>
            )}
          </div>
          {report.catalogs.map((catalog) => (
            <CatalogGroup key={catalog.id} catalog={catalog} filter={filter} />
          ))}
        </>
      )}

      <p className="fine-print">
        “Meets” means meets this rule's evaluated predicate only. Manual checks and rules without data are
        counted as not evaluated, never as meeting a rule.
      </p>
    </div>
  );
}
