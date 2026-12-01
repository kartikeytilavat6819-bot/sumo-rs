import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { App } from './App';
import { StandardsPanel } from './components/StandardsPanel';

describe('bridge-backed browser workspace', () => {
  it('renders bridge connection state without claiming a simulation or compliance', () => {
    const markup = renderToStaticMarkup(<><App /><StandardsPanel /></>);
    expect(markup).toContain('SUMO Lab');
    expect(markup).toContain('Connecting');
    expect(markup).toContain('Snapshot contract v1');
    expect(markup).toContain('No signal data');
    expect(markup).toContain('Not evaluated');
    expect(markup).toContain('Not captured');
    expect(markup).toContain('Not available: no bridge steps recorded');
    expect(markup).not.toContain('Compliant');
    expect(markup).not.toContain('Mock workspace');
    expect(markup).not.toContain('Illustrative metrics');
  });
});
