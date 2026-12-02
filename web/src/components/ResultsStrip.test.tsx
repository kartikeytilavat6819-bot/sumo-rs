import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { RESULTS_SCHEMA_VERSION, type MetricRow, type ResultsDocument } from '../lib/results';
import { ResultsStrip } from './ResultsStrip';

function doc(summary: MetricRow[], complete = true): ResultsDocument {
  return {
    schemaVersion: RESULTS_SCHEMA_VERSION,
    run: { scenarioHash: null, seed: 42, beginMs: 0, endMs: 60_000, stepMs: 100, recordedSteps: 600, complete },
    bins: [],
    summary,
    signals: [],
    notes: [],
  };
}

const experiment = doc([
  { metric: 'delay', value: 12.4, unit: 's', sampleSize: 30 },
  { metric: 'queue', value: 9, unit: 'veh', sampleSize: 60 },
  { metric: 'throughput', value: 1300, unit: 'veh/h', sampleSize: 20 },
  // A zero with no samples is not a measurement.
  { metric: 'busDelay', value: 0, unit: 's', sampleSize: 0 },
]);
const baseline = doc([
  { metric: 'delay', value: 15.5, unit: 's', sampleSize: 30 },
  { metric: 'queue', value: 6, unit: 'veh', sampleSize: 60 },
  { metric: 'throughput', value: 1300, unit: 'veh/h', sampleSize: 20 },
  { metric: 'busDelay', value: 4, unit: 's', sampleSize: 3 },
]);

const render = (props: Partial<Parameters<typeof ResultsStrip>[0]> = {}) =>
  renderToStaticMarkup(<ResultsStrip results={experiment} baseline={null} isBaselineView={false} {...props} />);

describe('ResultsStrip', () => {
  it('shows measured values with units and zero-sample rows as Not measured', () => {
    const markup = render();
    expect(markup).toContain('Average delay');
    expect(markup).toContain('12.4<span class="results-strip-unit"> s / vehicle');
    expect(markup).toContain('9.0<span class="results-strip-unit"> vehicles');
    expect(markup).toContain('1,300<span class="results-strip-unit"> veh / h');
    expect(markup.match(/Not measured/g)).toHaveLength(1);
    expect(markup).not.toMatch(/results-strip-value">0/);
    expect(markup).not.toContain('Travel time');
  });

  it('says "no baseline" once and invents no delta', () => {
    const markup = render();
    expect(markup.match(/no baseline/gi)).toHaveLength(1);
    expect(markup).not.toContain('results-strip-delta');
  });

  it('shows signed deltas with better / worse against a baseline', () => {
    const markup = render({ baseline });
    expect(markup).toContain('Results vs baseline');
    expect(markup).toContain('−3.1 (−20%) · better'); // delay 15.5 → 12.4
    expect(markup).toContain('+3.0 (+50%) · worse'); // queue 6 → 9
    expect(markup).toContain('>0 (&lt;1%)<'); // throughput unchanged: no marker
    expect(markup).toContain('not measured in both'); // bus delay n = 0 on the experiment
    expect(markup).not.toContain('no baseline');
  });

  it('tags stale results, but not the frozen baseline view', () => {
    expect(render({ stale: true })).toContain('Stale: design changed after this run');
    const frozen = renderToStaticMarkup(
      <ResultsStrip results={baseline} baseline={baseline} isBaselineView stale />,
    );
    expect(frozen).toContain('Baseline · frozen values');
    expect(frozen).toContain('15.5');
    expect(frozen).not.toContain('Stale');
    expect(frozen).not.toContain('results-strip-delta');
  });

  it('links to the full results section', () => {
    expect(render()).toContain('href="#metrics-heading"');
  });
});
