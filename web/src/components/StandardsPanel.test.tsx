import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { StandardsPanel } from './StandardsPanel';
import type { DelayQualityModel, StandardsReport } from '../lib/standards';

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
  delayQuality: null,
};

const delayQuality: DelayQualityModel = {
  control: 'signalized',
  measure: 'Mean simulated time loss per vehicle (SUMO timeLoss), used in place of HCM control delay',
  bands: [
    { band: 'A', maxDelayS: 10 },
    { band: 'B', maxDelayS: 20 },
    { band: 'C', maxDelayS: 35 },
    { band: 'D', maxDelayS: 55 },
    { band: 'E', maxDelayS: 80 },
    { band: 'F', maxDelayS: null },
  ],
  reason: null,
  caveat: 'Not an HCM capacity analysis and not a compliance determination.',
  section: 'Chapter 7, 7.1.2 Motor Vehicle Delay and Level of Service',
  source: {
    id: 'fhwa-hrt-04-091',
    publisher: 'Federal Highway Administration',
    title: 'Signalized Intersections: Informational Guide (FHWA-HRT-04-091)',
    edition: 'August 2004',
    revision: null,
    effectiveOn: null,
    url: 'https://www.fhwa.dot.gov/publications/research/safety/04091/07.cfm',
  },
};

describe('StandardsPanel', () => {
  it('shows separate headline counts and the non-compliance header', () => {
    const markup = renderToStaticMarkup(<StandardsPanel report={report} status="ready" />);
    expect(markup).toContain('2 rules evaluated, 5 not evaluated. Not a compliance determination.');
    expect(markup).toContain('1 meet · 1 do not meet');
    expect(markup).toContain('Warnings');
    expect(markup).toContain('Exceptions');
    expect(markup).toContain('1 not applicable');
    expect(markup).toContain('revision 3');
    expect(markup).not.toMatch(/compliant/i);
    expect(markup).not.toMatch(/score/i);
    expect(markup).not.toMatch(/>[^<]*\bpass(ed)?\b/i);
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
    expect(markup).toContain('Meets');
    expect(markup).toContain('Does not meet');
  });

  it('lists the worst outcome first', () => {
    const markup = renderToStaticMarkup(
      <StandardsPanel report={report} status="ready" initialFilter="all" />,
    );
    expect(markup.indexOf('MBTA-BS-ACCESS-001')).toBeLessThan(markup.indexOf('MBTA-BS-DWELL-001'));
  });

  it('starts on the attention filter so warnings are visible first', () => {
    const markup = renderToStaticMarkup(<StandardsPanel report={report} status="ready" />);
    expect(markup).toContain('Accessible path to the boarding area');
    expect(markup).not.toContain('Dwell zone holds one bus');
  });

  it('shows unknown counts as a dash with the reason, never as zero', () => {
    const markup = renderToStaticMarkup(<StandardsPanel />);
    expect(markup).toContain('Not evaluated');
    expect(markup).toContain('Rules not loaded.');
    expect(markup).toContain('Not a compliance determination.');
    expect(markup).not.toContain('<strong>0</strong>');
    expect(markup).not.toContain('0 rules evaluated');
    expect(markup).toContain('<strong>—</strong>');
    expect(markup).not.toMatch(/compliant/i);
  });

  it('reports an unavailable evaluator in plain words, with details behind a disclosure', () => {
    const markup = renderToStaticMarkup(
      <StandardsPanel status="error" error="standards_unavailable: no standards evaluator" />,
    );
    expect(markup).toContain('the evaluator isn&#x27;t connected');
    expect(markup).toContain('<summary>Technical details</summary>');
    expect(markup).toContain('standards_unavailable');
    expect(markup).toContain('Rules not loaded: evaluator not connected.');
    expect(markup).not.toContain('<strong>0</strong>');
  });

  it('bands measured delay with the cited signalized thresholds', () => {
    const markup = renderToStaticMarkup(
      <StandardsPanel
        report={{ ...report, delayQuality }}
        status="ready"
        delay={{ value: 27.34, sampleSize: 112 }}
      />,
    );
    expect(markup).toContain('LOS C');
    expect(markup).toContain('27.3 s/veh mean delay · n=112');
    expect(markup).toContain('A ≤ 10 s');
    expect(markup).toContain('F above');
    expect(markup).toContain('FHWA-HRT-04-091');
    expect(markup).toContain('https://www.fhwa.dot.gov/publications/research/safety/04091/07.cfm');
    expect(markup).toContain('not a compliance determination');
  });

  it('does not invent a LOS letter without a delay or a defined threshold', () => {
    const noDelay = renderToStaticMarkup(
      <StandardsPanel report={{ ...report, delayQuality }} status="ready" delay={{ value: null, sampleSize: 0 }} />,
    );
    expect(noDelay).not.toContain('LOS C');
    expect(noDelay).toContain('No delay measured: run the scenario first.');

    const unsignalized = renderToStaticMarkup(
      <StandardsPanel
        report={{ ...report, delayQuality: { ...delayQuality, control: 'unsignalized', bands: [], reason: 'No signal plan.' } }}
        status="ready"
        delay={{ value: 12, sampleSize: 40 }}
      />,
    );
    expect(unsignalized).not.toMatch(/LOS [A-F]\b/);
    expect(unsignalized).toContain('No signal plan.');

    const oldEvaluator = renderToStaticMarkup(
      <StandardsPanel report={report} status="ready" delay={{ value: 12, sampleSize: 40 }} />,
    );
    expect(oldEvaluator).toContain('This evaluator does not provide LOS thresholds.');
  });
});
