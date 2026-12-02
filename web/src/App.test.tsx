import css from './styles.css?raw';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { App } from './App';
import { CrossSectionPanel } from './components/CrossSectionPanel';
import { DemandPanel } from './components/DemandPanel';
import { MetricsPanel } from './components/MetricsPanel';
import { StandardsPanel } from './components/StandardsPanel';
import { RESULTS_SCHEMA_VERSION, type ResultsDocument } from './lib/results';

describe('bridge-backed browser workspace', () => {
  it('renders bridge connection state without claiming a simulation or compliance', () => {
    const markup = renderToStaticMarkup(<><App /><StandardsPanel /></>);
    expect(markup).toContain('SUMO Lab');
    expect(markup).toContain('Connecting');
    expect(markup).toContain('Snapshot contract v1');
    expect(markup).toContain('No signal data');
    expect(markup).toContain('Not evaluated');
    expect(markup).toContain('Not captured');
    expect(markup).toContain('No run yet');
    expect(markup).toContain('Run experiment');
    expect(markup).not.toContain('Nothing here is sent to the bridge');
    expect(markup).not.toContain('Compliant');
    expect(markup).not.toContain('Mock workspace');
    expect(markup).not.toContain('Illustrative metrics');
  });
});

const noop = () => {};

describe('component semantics', () => {
  it('gives every slider a value with units and keeps min/max out of its name', () => {
    const markup = renderToStaticMarkup(
      <>
        <CrossSectionPanel
          value={{
            lanesPerDirection: 1,
            laneWidthM: 3.4,
            sidewalkPresent: true,
            sidewalkWidthM: 2,
            busLane: true,
            bikeLane: false,
            bikeFacility: 'painted',
            bikeBufferM: 0,
            medianType: 'none',
            medianWidthM: 0,
            curbPresent: false,
            curbHeightM: 0.15,
          }}
          disabled={false}
          onChange={noop}
        />
        <DemandPanel value={{ passengerVehiclesPerHour: 1200, busesPerHour: 12 }} disabled={false} onChange={noop} />
      </>,
    );
    expect(markup.match(/type="range"/g)).toHaveLength(5);
    expect(markup.match(/aria-valuetext=/g)).toHaveLength(5);
    expect(markup).toContain('aria-valuetext="1 lane"');
    expect(markup).toContain('aria-valuetext="3.4 metres"');
    expect(markup).toContain('aria-valuetext="1,200 vehicles per hour"');
    expect(markup.match(/class="field-scale" aria-hidden="true"/g)).toHaveLength(5);
    expect(markup).toContain('Edits apply on the next run');
    expect(markup).toContain('Median, sidewalk and curb are design data');
    expect(markup).not.toContain('P11');
  });

  it('shows n = 0 as "Not measured", never as a zero, and draws sparse runs as points', () => {
    const results: ResultsDocument = {
      schemaVersion: RESULTS_SCHEMA_VERSION,
      run: { scenarioHash: null, seed: 42, beginMs: 0, endMs: 5800, stepMs: 100, recordedSteps: 58, complete: false },
      bins: [
        { startMs: 0, endMs: 60_000, values: { delay: 1.2 } },
        { startMs: 60_000, endMs: 120_000, values: { delay: 2.2 } },
      ],
      summary: [
        { metric: 'delay', value: 1.2, unit: 's', sampleSize: 3 },
        { metric: 'throughput', value: 0, unit: 'veh/h', sampleSize: 0 },
      ],
      signals: [],
      notes: [],
    };
    const markup = renderToStaticMarkup(
      <MetricsPanel results={results} baseline={null} isBaselineView={false} onCaptureBaseline={noop} />,
    );
    // delay is measured; queue, throughput, travel time and bus delay have n = 0.
    expect(markup.match(/Not measured/g)).toHaveLength(4);
    expect(markup).toContain('>1.2<');
    expect(markup).not.toMatch(/class="metric-value">0</);
    expect(markup.match(/class="chart-point"/g)).toHaveLength(2);
    expect(markup).not.toContain('url(#chart-fill)');
  });
});

describe('stylesheet quality floor', () => {
  const luminance = (hex: string) =>
    [1, 3, 5]
      .map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)
      .map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4))
      .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
  const contrast = (a: string, b: string) => {
    const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
    return (hi + 0.05) / (lo + 0.05);
  };
  // Rules that sit on the dark top bar, plus decorative "/" and "·" separators.
  const exempt = /^\.(topbar|brand|brand strong|brand-mark|workspace-subtitle|bridge-pill|version-label|breadcrumb span|page-heading p span)$/;

  it('keeps text on light panels at 4.5:1 or better', () => {
    const failures: string[] = [];
    for (const [, selector, body] of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
      const name = selector.trim().split('\n').pop()!.trim();
      for (const [, colour] of body.matchAll(/(?<![-\w])color:\s*(#[0-9a-f]{6})\b/gi)) {
        // #f2f4eb is the darkest light panel surface the muted text sits on.
        if (!exempt.test(name) && contrast(colour, '#f2f4eb') < 4.5) failures.push(`${name} ${colour}`);
      }
    }
    expect(failures).toEqual([]);
    const muted = css.match(/--muted:\s*(#[0-9a-f]{6})/)![1];
    expect(contrast(muted, '#f2f4eb')).toBeGreaterThanOrEqual(4.5);
  });

  it('has a 12px type floor and reduced-motion, print and touch rules', () => {
    const sizes = [...css.matchAll(/font-size:\s*(\d+)px/g)].map((m) => Number(m[1]));
    expect(sizes.length).toBeGreaterThan(20); // the stylesheet really loaded
    expect(Math.min(...sizes)).toBeGreaterThanOrEqual(12);
    expect(css).toContain('@media (prefers-reduced-motion: reduce)');
    expect(css).toContain('@media print');
    expect(css).toContain('@media (pointer: coarse)');
  });
});
