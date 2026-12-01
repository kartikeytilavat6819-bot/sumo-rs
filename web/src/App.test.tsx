import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { App } from './App';
import { StandardsPanel } from './components/StandardsPanel';

describe('browser scaffold', () => {
  it('renders without claiming a live simulation or standards determination', () => {
    const markup = renderToStaticMarkup(<><App /><StandardsPanel /></>);
    expect(markup).toContain('SUMO Lab');
    expect(markup).toContain('Mock workspace');
    expect(markup).toContain('Not evaluated');
    expect(markup).toContain('No connection to SUMO');
    expect(markup).not.toContain('Compliant');
  });
});
