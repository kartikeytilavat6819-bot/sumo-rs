import { useState } from 'react';
import {
  notEvaluatedTotal,
  type StandardsCatalog,
  type StandardsCounts,
  type StandardsOutcome,
  type StandardsReport,
  type StandardsResult,
} from '../lib/standards';
import { Icon } from './Icon';

type OutcomeFilter = 'attention' | 'all' | StandardsOutcome;

const FILTERS: { id: OutcomeFilter; label: string }[] = [
  { id: 'attention', label: 'Errors, warnings, exceptions' },
  { id: 'all', label: 'All rules' },
  { id: 'error', label: 'Errors only' },
  { id: 'warning', label: 'Warnings only' },
  { id: 'exception', label: 'Exceptions only' },
  { id: 'pass', label: 'Passed only' },
  { id: 'not_evaluated', label: 'Not evaluated only' },
  { id: 'not_applicable', label: 'Not applicable only' },
];

const OUTCOME_LABEL: Record<StandardsOutcome, string> = {
  pass: 'Passed',
  error: 'Error',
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

const EMPTY_COUNTS: StandardsCounts = {
  evaluated: 0,
  passed: 0,
  error: 0,
  warning: 0,
  exception: 0,
  notApplicable: 0,
  notEvaluated: 0,
};

export interface StandardsPanelProps {
  report?: StandardsReport | null;
  status?: 'idle' | 'loading' | 'ready' | 'error';
  error?: string | null;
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
  const shown = catalog.results.filter((result) => matches(result, filter));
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

export function StandardsPanel({
  report = null,
  status = 'idle',
  error = null,
  initialFilter = 'attention',
  onReload,
}: StandardsPanelProps) {
  const [filter, setFilter] = useState<OutcomeFilter>(initialFilter);
  const counts = report?.counts ?? EMPTY_COUNTS;
  const notEvaluated = notEvaluatedTotal(counts);

  return (
    <div className="panel-stack">
      <div className="panel-intro">
        <span className="eyebrow">Public source registry</span>
        <h2>Standards</h2>
        <p>
          {report
            ? `${report.scenario.name} · revision ${report.scenario.revision}`
            : 'No evaluation results are loaded. Every rule is not evaluated.'}
        </p>
      </div>

      {status === 'error' && (
        <p className="notice" role="alert">
          <Icon name="info" size={14} />
          <span>Standards results unavailable: {error}</span>
        </p>
      )}
      {status === 'loading' && <p className="fine-print">Evaluating the active scenario…</p>}

      <div className="status-grid" aria-label="Standards evaluation summary">
        <div>
          <strong>{counts.evaluated}</strong>
          <span>Evaluated</span>
          <small>{counts.passed} passed · {counts.error} error</small>
        </div>
        <div><strong>{counts.warning}</strong><span>Warnings</span></div>
        <div><strong>{counts.exception}</strong><span>Exceptions</span></div>
        <div>
          <strong>{notEvaluated}</strong>
          <span>Not evaluated</span>
          <small>{counts.notApplicable} not applicable · {counts.notEvaluated} no data</small>
        </div>
      </div>

      <p className="fine-print">
        {counts.evaluated} rules evaluated, {notEvaluated} not evaluated. Not a compliance determination.
      </p>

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
        Results map one-to-one to the rule engine outcomes; manual checks and undecidable predicates are
        never compliance. This scaffold does not claim full or partial standards compliance.
      </p>
    </div>
  );
}
