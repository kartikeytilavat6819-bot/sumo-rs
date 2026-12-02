/**
 * Client for the bridge's `/standards` endpoint.
 *
 * The rules live in Rust (`crates/standards_adapter`), so the browser never
 * guesses an outcome: it asks the bridge, validates the report, and renders it.
 * Counts are kept separate — evaluated, warning, exception, not evaluated —
 * and nothing here produces a compliance score.
 */
import { useCallback, useEffect, useState } from 'react';

export const STANDARDS_SCHEMA_VERSION = 1;

export type StandardsOutcome =
  | 'pass'
  | 'error'
  | 'warning'
  | 'exception'
  | 'not_applicable'
  | 'not_evaluated';

export type StandardsSeverity = 'error' | 'warning';

export interface StandardsSource {
  id: string;
  publisher: string;
  title: string;
  edition: string;
  revision: string | null;
  effectiveOn: string | null;
  url: string;
}

export interface StandardsInput {
  path: string;
  value: unknown;
}

export interface StandardsResult {
  ruleId: string;
  title: string;
  requirement: string;
  outcome: StandardsOutcome;
  severity: StandardsSeverity;
  section: string;
  locator: string | null;
  applicability: string;
  inputs: StandardsInput[];
  detail: string;
  source: StandardsSource;
}

export interface StandardsCounts {
  evaluated: number;
  passed: number;
  error: number;
  warning: number;
  exception: number;
  notApplicable: number;
  notEvaluated: number;
}

export interface StandardsCatalog {
  id: string;
  name: string;
  version: string;
  counts: StandardsCounts;
  results: StandardsResult[];
}

/** One LOS band: delay above the previous bound, up to `maxDelayS` inclusive; null = open-ended. */
export interface LosBand {
  band: string;
  maxDelayS: number | null;
}

/** Cited LOS thresholds for the scenario's control type, shipped by the evaluator. */
export interface DelayQualityModel {
  control: string;
  measure: string;
  /** Empty when no published threshold applies; `reason` says why. */
  bands: LosBand[];
  reason: string | null;
  caveat: string;
  section: string;
  source: StandardsSource;
}

export interface StandardsReport {
  schemaVersion: number;
  scenario: { id: string; revision: number; name: string };
  counts: StandardsCounts;
  catalogs: StandardsCatalog[];
  /** Null when the evaluator predates the LOS model. */
  delayQuality: DelayQualityModel | null;
}

export class StandardsProtocolError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'StandardsProtocolError';
  }
}

const OUTCOMES: StandardsOutcome[] = [
  'pass',
  'error',
  'warning',
  'exception',
  'not_applicable',
  'not_evaluated',
];

/** The "not evaluated" headline: not applicable + no data. */
export function notEvaluatedTotal(counts: StandardsCounts): number {
  return counts.notApplicable + counts.notEvaluated;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function text(record: Record<string, unknown>, field: string, where: string): string {
  const value = record[field];
  if (typeof value !== 'string') throw new StandardsProtocolError(`${where}.${field} must be a string`);
  return value;
}

function optionalText(record: Record<string, unknown>, field: string, where: string): string | null {
  const value = record[field];
  if (value === null || value === undefined) return null;
  if (typeof value !== 'string') throw new StandardsProtocolError(`${where}.${field} must be a string or null`);
  return value;
}

function count(record: Record<string, unknown>, field: string, where: string): number {
  const value = record[field];
  if (typeof value !== 'number' || !Number.isInteger(value) || value < 0) {
    throw new StandardsProtocolError(`${where}.${field} must be a non-negative integer`);
  }
  return value;
}

function array(record: Record<string, unknown>, field: string, where: string): unknown[] {
  const value = record[field];
  if (!Array.isArray(value)) throw new StandardsProtocolError(`${where}.${field} must be an array`);
  return value;
}

export function parseCounts(value: unknown, where = 'counts'): StandardsCounts {
  if (!isRecord(value)) throw new StandardsProtocolError(`${where} must be an object`);
  return {
    evaluated: count(value, 'evaluated', where),
    passed: count(value, 'passed', where),
    error: count(value, 'error', where),
    warning: count(value, 'warning', where),
    exception: count(value, 'exception', where),
    notApplicable: count(value, 'notApplicable', where),
    notEvaluated: count(value, 'notEvaluated', where),
  };
}

function parseSource(value: unknown, where: string): StandardsSource {
  if (!isRecord(value)) throw new StandardsProtocolError(`${where} must be an object`);
  const url = text(value, 'url', where);
  if (url !== '' && !/^https?:\/\//.test(url)) {
    throw new StandardsProtocolError(`${where}.url must be an http(s) url`);
  }
  return {
    id: text(value, 'id', where),
    publisher: text(value, 'publisher', where),
    title: text(value, 'title', where),
    edition: text(value, 'edition', where),
    revision: optionalText(value, 'revision', where),
    effectiveOn: optionalText(value, 'effectiveOn', where),
    url,
  };
}

function parseInputs(value: unknown, where: string): StandardsInput[] {
  if (!Array.isArray(value)) throw new StandardsProtocolError(`${where} must be an array`);
  return value.map((entry, index) => {
    if (!isRecord(entry)) throw new StandardsProtocolError(`${where}[${index}] must be an object`);
    return { path: text(entry, 'path', `${where}[${index}]`), value: entry.value ?? null };
  });
}

function parseResult(value: unknown, where: string): StandardsResult {
  if (!isRecord(value)) throw new StandardsProtocolError(`${where} must be an object`);
  const outcome = text(value, 'outcome', where) as StandardsOutcome;
  if (!OUTCOMES.includes(outcome)) {
    throw new StandardsProtocolError(`${where}.outcome "${outcome}" is not a rule outcome`);
  }
  const severity = text(value, 'severity', where);
  if (severity !== 'error' && severity !== 'warning') {
    throw new StandardsProtocolError(`${where}.severity must be "error" or "warning"`);
  }
  return {
    ruleId: text(value, 'ruleId', where),
    title: text(value, 'title', where),
    requirement: text(value, 'requirement', where),
    outcome,
    severity,
    section: text(value, 'section', where),
    locator: optionalText(value, 'locator', where),
    applicability: text(value, 'applicability', where),
    inputs: parseInputs(value.inputs, `${where}.inputs`),
    detail: text(value, 'detail', where),
    source: parseSource(value.source, `${where}.source`),
  };
}

function parseCatalog(value: unknown, index: number): StandardsCatalog {
  const where = `catalogs[${index}]`;
  if (!isRecord(value)) throw new StandardsProtocolError(`${where} must be an object`);
  const results = array(value, 'results', where).map((entry, resultIndex) =>
    parseResult(entry, `${where}.results[${resultIndex}]`),
  );
  return {
    id: text(value, 'id', where),
    name: text(value, 'name', where),
    version: text(value, 'version', where),
    counts: parseCounts(value.counts, `${where}.counts`),
    results,
  };
}

function parseDelayQuality(value: unknown): DelayQualityModel | null {
  if (value === undefined || value === null) return null;
  const where = 'delayQuality';
  if (!isRecord(value)) throw new StandardsProtocolError(`${where} must be an object`);
  let previous = -Infinity;
  const bands = array(value, 'bands', where).map((entry, index) => {
    const at = `${where}.bands[${index}]`;
    if (!isRecord(entry)) throw new StandardsProtocolError(`${at} must be an object`);
    const max = entry.maxDelayS ?? null;
    if (max !== null && (typeof max !== 'number' || !(max > previous))) {
      throw new StandardsProtocolError(`${at}.maxDelayS must be an increasing number or null`);
    }
    if (previous === Infinity) throw new StandardsProtocolError(`${at} follows the open-ended band`);
    previous = max ?? Infinity;
    return { band: text(entry, 'band', at), maxDelayS: max };
  });
  return {
    control: text(value, 'control', where),
    measure: text(value, 'measure', where),
    bands,
    reason: optionalText(value, 'reason', where),
    caveat: text(value, 'caveat', where),
    section: text(value, 'section', where),
    source: parseSource(value.source, `${where}.source`),
  };
}

/**
 * LOS letter for a measured delay, or null when the model has no threshold for
 * this control type or the delay is not available. Bounds are inclusive.
 */
export function losBand(model: DelayQualityModel | null, delayS: number | null): string | null {
  if (model === null || delayS === null || !Number.isFinite(delayS) || delayS < 0) return null;
  const band = model.bands.find((entry) => entry.maxDelayS === null || delayS <= entry.maxDelayS);
  return band?.band ?? null;
}

/** Validate a report. A newer contract is rejected, never half-read (A13). */
export function parseStandardsReport(value: unknown): StandardsReport {
  if (!isRecord(value)) throw new StandardsProtocolError('Standards report must be a JSON object');
  const version = value.schemaVersion;
  if (typeof version !== 'number' || !Number.isInteger(version) || version < 1) {
    throw new StandardsProtocolError('Standards report is missing numeric "schemaVersion"');
  }
  if (version > STANDARDS_SCHEMA_VERSION) {
    throw new StandardsProtocolError(
      `Standards report schema version ${version} is newer than the supported version ${STANDARDS_SCHEMA_VERSION}; upgrade this frontend`,
    );
  }
  if (!isRecord(value.scenario)) throw new StandardsProtocolError('Standards report is missing "scenario"');
  return {
    schemaVersion: version,
    scenario: {
      id: text(value.scenario, 'id', 'scenario'),
      revision: count(value.scenario, 'revision', 'scenario'),
      name: text(value.scenario, 'name', 'scenario'),
    },
    counts: parseCounts(value.counts),
    catalogs: array(value, 'catalogs', 'report').map(parseCatalog),
    delayQuality: parseDelayQuality(value.delayQuality),
  };
}

/**
 * `/standards` for a bridge endpoint. Accepts the WebSocket URL the app already
 * uses (`ws://host:port/ws`) so both channels need one setting.
 */
export function standardsEndpoint(bridgeUrl: string): string {
  const base = bridgeUrl.trim().replace(/\/+$/, '');
  const http = base.replace(/^ws(s?):\/\//i, 'http$1://');
  const origin = http.replace(/\/ws$/, '');
  return `${origin}/standards`;
}

export interface StandardsErrorBody {
  code: string;
  message: string;
}

async function errorFromResponse(response: Response): Promise<string> {
  let body: unknown;
  try {
    body = await response.json();
  } catch {
    return `Bridge answered ${response.status} without a JSON error`;
  }
  if (isRecord(body) && isRecord(body.error)) {
    const code = typeof body.error.code === 'string' ? body.error.code : 'unknown';
    const message = typeof body.error.message === 'string' ? body.error.message : '';
    return `${code}: ${message || 'no message'}`;
  }
  return `Bridge answered ${response.status}`;
}

/**
 * Fetch results for the bridge's active scenario, or for `scenario` when one is
 * supplied (the edited document the browser is showing).
 */
export async function fetchStandards(
  endpoint: string,
  scenario?: unknown,
  fetchImpl: typeof fetch = fetch,
): Promise<StandardsReport> {
  let response: Response;
  try {
    response = await fetchImpl(
      endpoint,
      scenario === undefined
        ? { headers: { Accept: 'application/json' } }
        : {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ scenario }),
          },
    );
  } catch (error) {
    throw new StandardsProtocolError(
      `Could not reach the standards endpoint at ${endpoint}: ${error instanceof Error ? error.message : String(error)}`,
    );
  }
  if (!response.ok) throw new StandardsProtocolError(await errorFromResponse(response));
  return parseStandardsReport(await response.json());
}

export type StandardsStatus = 'idle' | 'loading' | 'ready' | 'error';

export interface StandardsState {
  status: StandardsStatus;
  report: StandardsReport | null;
  error: string | null;
  reload: () => void;
}

/** Ask the bridge for the active scenario's results once the panel mounts. */
export function useStandards(endpoint: string): StandardsState {
  const [status, setStatus] = useState<StandardsStatus>('loading');
  const [report, setReport] = useState<StandardsReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let cancelled = false;
    setStatus('loading');
    setError(null);
    fetchStandards(endpoint).then(
      (next) => {
        if (cancelled) return;
        setReport(next);
        setStatus('ready');
      },
      (failure: unknown) => {
        if (cancelled) return;
        setReport(null);
        setError(failure instanceof Error ? failure.message : String(failure));
        setStatus('error');
      },
    );
    return () => {
      cancelled = true;
    };
  }, [endpoint, attempt]);

  const reload = useCallback(() => setAttempt((current) => current + 1), []);
  return { status, report, error, reload };
}

