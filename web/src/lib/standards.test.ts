import { describe, expect, it } from 'vitest';
import {
  StandardsProtocolError,
  fetchStandards,
  losBand,
  notEvaluatedTotal,
  parseStandardsReport,
  standardsEndpoint,
} from './standards';

const report = {
  schemaVersion: 1,
  scenario: { id: 'ma-intersection', revision: 1, name: 'Sample MA intersection' },
  counts: {
    evaluated: 2,
    passed: 1,
    error: 1,
    warning: 1,
    exception: 0,
    notApplicable: 3,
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
        notApplicable: 3,
        notEvaluated: 4,
      },
      results: [
        {
          ruleId: 'MBTA-BS-DWELL-001',
          title: 'Dwell zone holds one bus',
          requirement: 'The dwell zone is normally one bus length.',
          outcome: 'pass',
          severity: 'warning',
          section: 'Chapter 4, p. 37',
          locator: null,
          applicability: 'any scenario',
          inputs: [{ path: 'fleet.bus_length_ft', value: 40 }],
          detail: 'Automated check passed.',
          source: {
            id: 'mbta-bus-stop-design-guide-2025',
            publisher: 'Massachusetts Bay Transportation Authority',
            title: 'Bus Stop Design Guide',
            edition: 'February 2025',
            revision: null,
            effectiveOn: null,
            url: 'https://cdn.mbta.com/bus-stop-design-guide.pdf',
          },
        },
      ],
    },
  ],
};

/** What `crates/standards_adapter/src/los.rs` sends for a signalized scenario. */
const signalizedModel = {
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
  caveat: 'Delay-quality band from simulated delay only.',
  section: 'Chapter 7, 7.1.2 Motor Vehicle Delay and Level of Service',
  source: {
    id: 'fhwa-hrt-04-091',
    publisher: 'Federal Highway Administration',
    title: 'Signalized Intersections: Informational Guide (FHWA-HRT-04-091)',
    edition: 'August 2004',
    revision: 'Table 33, restating HCM 2000 thresholds',
    effectiveOn: null,
    url: 'https://www.fhwa.dot.gov/publications/research/safety/04091/07.cfm',
  },
};

describe('standards report contract', () => {
  it('accepts a schema v1 report and keeps the counts separate', () => {
    const parsed = parseStandardsReport(report);
    expect(parsed.scenario.id).toBe('ma-intersection');
    expect(parsed.catalogs[0].results[0].ruleId).toBe('MBTA-BS-DWELL-001');
    expect(notEvaluatedTotal(parsed.counts)).toBe(7);
    // An evaluator without the LOS model still parses; LOS is then not evaluated.
    expect(parsed.delayQuality).toBeNull();
  });

  it('parses the cited LOS model and bands delay with inclusive upper bounds', () => {
    const parsed = parseStandardsReport({ ...report, delayQuality: signalizedModel });
    const model = parsed.delayQuality;
    expect(model?.source.url).toBe('https://www.fhwa.dot.gov/publications/research/safety/04091/07.cfm');
    expect(losBand(model, 0)).toBe('A');
    expect(losBand(model, 10)).toBe('A');
    expect(losBand(model, 10.01)).toBe('B');
    expect(losBand(model, 35)).toBe('C');
    expect(losBand(model, 80)).toBe('E');
    expect(losBand(model, 80.1)).toBe('F');
    expect(losBand(model, null)).toBeNull();
    expect(losBand(model, Number.NaN)).toBeNull();
    expect(losBand(null, 12)).toBeNull();
  });

  it('gives no LOS letter where no delay threshold is defined', () => {
    const parsed = parseStandardsReport({
      ...report,
      delayQuality: { ...signalizedModel, control: 'unsignalized', bands: [], reason: 'No signal plan.' },
    });
    expect(losBand(parsed.delayQuality, 12)).toBeNull();
    expect(parsed.delayQuality?.reason).toBe('No signal plan.');
  });

  it('rejects LOS bands that are not increasing', () => {
    const bands = [{ band: 'A', maxDelayS: 20 }, { band: 'B', maxDelayS: 10 }];
    expect(() => parseStandardsReport({ ...report, delayQuality: { ...signalizedModel, bands } })).toThrow(
      /increasing/,
    );
  });

  it('rejects a newer report version instead of half-reading it', () => {
    expect(() => parseStandardsReport({ ...report, schemaVersion: 2 })).toThrow(
      /newer than the supported version/,
    );
  });

  it('rejects an outcome the rule engine cannot produce', () => {
    const broken = structuredClone(report);
    broken.catalogs[0].results[0].outcome = 'compliant';
    expect(() => parseStandardsReport(broken)).toThrow(StandardsProtocolError);
  });

  it('rejects a result without a citation section or source', () => {
    const missingSection = structuredClone(report);
    delete (missingSection.catalogs[0].results[0] as { section?: string }).section;
    expect(() => parseStandardsReport(missingSection)).toThrow(/section must be a string/);

    const noSource = structuredClone(report);
    delete (noSource.catalogs[0].results[0] as { source?: unknown }).source;
    expect(() => parseStandardsReport(noSource)).toThrow(/source must be an object/);
  });

  it('derives the HTTP endpoint from the WebSocket URL', () => {
    expect(standardsEndpoint('ws://127.0.0.1:8765/ws')).toBe('http://127.0.0.1:8765/standards');
    expect(standardsEndpoint('wss://example.test/bridge/ws')).toBe(
      'https://example.test/bridge/standards',
    );
  });
});

describe('fetchStandards', () => {
  it('GETs the bridge active scenario', async () => {
    const calls: { url: string; init?: RequestInit }[] = [];
    const stub = (async (url: string, init?: RequestInit) => {
      calls.push({ url, init });
      return { ok: true, status: 200, json: async () => report };
    }) as unknown as typeof fetch;

    const parsed = await fetchStandards('http://127.0.0.1:8765/standards', undefined, stub);
    expect(parsed.counts.evaluated).toBe(2);
    expect(calls[0].init?.method).toBeUndefined();
  });

  it('POSTs an edited scenario when one is supplied', async () => {
    let body: unknown;
    const stub = (async (_url: string, init?: RequestInit) => {
      body = init?.body && JSON.parse(String(init.body));
      return { ok: true, status: 200, json: async () => report };
    }) as unknown as typeof fetch;

    await fetchStandards('http://127.0.0.1:8765/standards', { id: 'experiment-7' }, stub);
    expect(body).toEqual({ scenario: { id: 'experiment-7' } });
  });

  it('surfaces the bridge error code and message', async () => {
    const stub = (async () => ({
      ok: false,
      status: 503,
      json: async () => ({
        error: { code: 'standards_unavailable', message: 'no standards evaluator configured' },
      }),
    })) as unknown as typeof fetch;

    await expect(fetchStandards('http://127.0.0.1:8765/standards', undefined, stub)).rejects.toThrow(
      /standards_unavailable: no standards evaluator configured/,
    );
  });
});
