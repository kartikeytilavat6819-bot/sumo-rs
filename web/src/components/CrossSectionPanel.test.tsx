import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { CrossSectionPanel } from './CrossSectionPanel';
import type { ScenarioEdge } from '../lib/runLoop';

const value = { lanesPerDirection: 2, laneWidthM: 3.5, sidewalkWidthM: 2, busLane: false, bikeLane: false };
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
    expect(html.indexOf('Lanes per direction')).toBeLessThan(html.indexOf('Sidewalk width'));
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
