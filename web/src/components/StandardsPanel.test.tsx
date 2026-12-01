import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { StandardsPanel } from './StandardsPanel';
import type { StandardsReport } from '../lib/standards';

const source = {
  id: 'mbta-bus-stop-design-guide-2025',
  publisher: 'Massachusetts Bay Transportation Authority',
  title: 'Bus Stop Design Guide',
  edition: 'February 2025',
  revision: '2026-11-30',
  effectiveOn: null,
  url: 'https://cdn.mbta.com/bus-stop-design-guide.pdf',
};

const report: StandardsReport = {
  schemaVersion: 1,
  scenario: { id: 'ma-intersection', revision: 3, name: 'Sample MA intersection' },
  counts: {
    evaluated: 2,
    passed: 1,
    error: 1,
    warning: 1,
    exception: 0,
    notApplicable: 1,
    notEvaluated: 4,
  },
  catalogs: [
    {
      id: 'mbta',
      name: 'MBTA bus-stop operations',
      version: '2026-11',
      counts: {
        evaluated: 2,
        passed: 1,
        error: 1,
        warning: 1,
        exception: 0,
        notApplicable: 1,
        notEvaluated: 4,
      },
      results: [
        {
          ruleId: 'MBTA-BS-DWELL-001',
          title: 'Dwell zone holds one bus',
          requirement: 'The dwell zone is normally one bus length.',
          outcome: 'pass',
          severity: 'warning',
          section: 'Chapter 4, Bus Stop Length Guidelines, p. 37',
          locator: null,
          applicability: 'any scenario',
          inputs: [
            { path: 'design.dwell_zone_length_ft', value: 65.6 },
            { path: 'fleet.bus_length_ft', value: 40 },
          ],
          detail: 'Automated check passed.',
          source,
        },
        {
          ruleId: 'MBTA-BS-ACCESS-001',
          title: 'Accessible path to the boarding area',
          requirement: 'Provide an accessible path between the sidewalk and the boarding area.',
          outcome: 'error',
          severity: 'error',
          section: 'Chapter 5, Accessibility',
          locator: 'p. 44',
          applicability: 'any scenario',
          inputs: [{ path: 'stop.accessible', value: false }],
          detail: 'Automated check failed.',
          source,
        },
      ],
    },
  ],
};

describe('StandardsPanel', () => {
  it('shows separate headline counts and the non-compliance header', () => {
    const markup = renderToStaticMarkup(<StandardsPanel report={report} status="ready" />);
    expect(markup).toContain('2 rules evaluated, 5 not evaluated. Not a compliance determination.');
    expect(markup).toContain('1 passed');
    expect(markup).toContain('1 error');
    expect(markup).toContain('Warnings');
    expect(markup).toContain('Exceptions');
    expect(markup).toContain('1 not applicable');
    expect(markup).toContain('revision 3');
    expect(markup).not.toMatch(/compliant/i);
    expect(markup).not.toContain('score');
  });

  it('renders a citation, section, applicability and the inputs a rule read', () => {
    const markup = renderToStaticMarkup(
      <StandardsPanel report={report} status="ready" initialFilter="all" />,
    );
    expect(markup).toContain('Bus Stop Design Guide');
    expect(markup).toContain('February 2025 · 2026-11-30');
    expect(markup).toContain('https://cdn.mbta.com/bus-stop-design-guide.pdf');
    expect(markup).toContain('any scenario');
    expect(markup).toContain('design.dwell_zone_length_ft');
    expect(markup).toContain('65.6');
    expect(markup).toContain('Automated check failed.');
    expect(markup).toContain('MBTA-BS-ACCESS-001');
    expect(markup).toContain('Passed');
    expect(markup).toContain('Error');
  });

  it('starts on the attention filter so warnings are visible first', () => {
    const markup = renderToStaticMarkup(<StandardsPanel report={report} status="ready" />);
    expect(markup).toContain('Accessible path to the boarding area');
    expect(markup).not.toContain('Dwell zone holds one bus');
  });

  it('keeps the registry usable when no report is loaded', () => {
    const markup = renderToStaticMarkup(<StandardsPanel />);
    expect(markup).toContain('Not evaluated');
    expect(markup).toContain('0 rules evaluated, 0 not evaluated. Not a compliance determination.');
    expect(markup).not.toMatch(/compliant/i);
  });

  it('reports an unavailable standards endpoint without inventing results', () => {
    const markup = renderToStaticMarkup(
      <StandardsPanel status="error" error="standards_unavailable: no standards evaluator" />,
    );
    expect(markup).toContain('standards_unavailable');
    expect(markup).toContain('0 rules evaluated, 0 not evaluated.');
  });
});
