import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { CrossSectionPanel } from './CrossSectionPanel';
import type { ScenarioEdge } from '../lib/runLoop';

const value = {
  lanesPerDirection: 2,
  laneWidthM: 3.5,
  sidewalkPresent: true,
  sidewalkWidthM: 2,
  busLane: false,
  bikeLane: false,
  bikeFacility: 'painted' as const,
  bikeBufferM: 0,
  medianType: 'none' as const,
  medianWidthM: 0,
  curbPresent: false,
  curbHeightM: 0.15,
};
const lane = (id: string) => ({ id, use: 'general', direction: 'forward', width_m: 3.5 });
const edges: ScenarioEdge[] = [
  { id: 'in0', lanes: [lane('in0_0'), lane('in0_1')] },
  { id: 'in1', name: 'Main St', lanes: [lane('in1_0'), lane('in1_1'), lane('in1_2')] },
];
const noop = () => {};

describe('CrossSectionPanel', () => {
  it('keeps the single-street layout for one edge', () => {
    const html = renderToStaticMarkup(
      <CrossSectionPanel value={value} disabled={false} onChange={noop} edges={edges.slice(0, 1)} onChangeOverrides={noop} />,
    );
    expect(html).not.toContain('approach-list');
    expect(html).toContain('id="bus-lane"');
    expect(html).toContain('Total road width');
    expect(html).toContain('Median');
    expect(html).toContain('Sidewalk');
    expect(html).not.toContain('Buffer width');
    expect(html.indexOf('Lanes per direction')).toBeLessThan(html.indexOf('Sidewalk width'));
  });

  it('offers the bike facility and buffer when a bike lane is on', () => {
    const html = renderToStaticMarkup(
      <CrossSectionPanel
        value={{ ...value, bikeLane: true, bikeFacility: 'buffered', bikeBufferM: 0.6, medianType: 'raised', medianWidthM: 1.2, curbPresent: true }}
        disabled={false}
        onChange={noop}
        edges={edges.slice(0, 1)}
        onChangeOverrides={noop}
      />,
    );
    expect(html).toContain('Bike facility');
    expect(html).toContain('Buffered lane');
    expect(html).toContain('Buffer width');
    expect(html).toContain('Median width');
    expect(html).toContain('Curb height');
  });

  it('lists each approach with its lane count, editable on its own', () => {
    const html = renderToStaticMarkup(
      <CrossSectionPanel
        value={value}
        disabled={false}
        onChange={noop}
        edges={edges}
        overrides={{ in1: { ...value, lanesPerDirection: 3 } }}
        onChangeOverrides={noop}
      />,
    );
    expect(html.match(/<span>Sidewalk width<\/span>/g)).toHaveLength(1);
    expect(html).toContain('Approach 1 (in0)');
    expect(html).toContain('Main St');
    expect(html).toContain('2 lanes');
    expect(html).toContain('3 lanes<span class="approach-custom"> · own design</span>');
    expect(html).toContain('id="in1-bus-lane"');
    expect(html.match(/Apply to all approaches/g)).toHaveLength(2);
    expect(html.match(/Reset to default/g)).toHaveLength(1);
  });
});
