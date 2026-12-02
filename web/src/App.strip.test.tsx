import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vitest';
import type { BridgeState } from './lib/bridge';
import type { Snapshot } from './lib/timeline';

const step = (simTimeMs: number, speedMps: number): Snapshot => ({
  schemaVersion: 1,
  simTimeMs,
  vehicles: [
    { id: 'v0', typeId: 'car', x: 0, y: 0, angleDeg: 0, speedMps, roadId: 'e0', laneId: 'e0_0', lanePositionM: 0 },
  ],
  trafficLights: [],
});

vi.mock('./lib/bridge', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./lib/bridge')>();
  const state: BridgeState = {
    status: 'open',
    error: null,
    scene: null,
    sceneError: null,
    frames: [step(0, 0), step(100, 0)],
    run: null,
    endpoint: actual.BRIDGE_URL,
    reconnect: () => {},
  };
  return { ...actual, useBridge: () => state };
});

describe('App results strip', () => {
  it('puts the headline numbers above the workspace once results exist', async () => {
    const { App } = await import('./App');
    const markup = renderToStaticMarkup(<App />);
    const strip = markup.indexOf('class="results-strip');
    expect(strip).toBeGreaterThan(markup.indexOf('class="page-heading"'));
    expect(strip).toBeLessThan(markup.indexOf('class="workspace-grid"'));
    expect(markup).toContain('Results · no baseline');
    expect(markup).toContain('Full results');
  });
});
