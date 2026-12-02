import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { App } from '../App';
import type { Survey } from '../lib/location';
import { LocationPanel, LocationView, ScenarioSourceLine, type LocationStatus, type LocationViewProps } from './LocationPanel';

const noop = () => {};
const source = { provider: 'OpenStreetMap', license: 'ODbL-1.0', url: 'https://www.openstreetmap.org/node/1', fetchedAt: '2026-12-01T00:00:00Z' } as const;
const place = { label: 'Kenmore Square, Boston', lat: 42.3489, lon: -71.0952 };
const survey: Survey = {
  surveyId: 's1',
  source,
  junctions: [
    { id: 'n1', lat: 42.349, lon: -71.095, name: 'Beacon St & Brookline Ave', approaches: 4, classes: ['primary', 'secondary'], distanceM: 61.7, signals: true },
    { id: 'n2', lat: 42.35, lon: -71.096, name: '', approaches: 3, classes: ['residential'], distanceM: 240, signals: false },
  ],
};

function view(status: LocationStatus, extra: Partial<LocationViewProps> = {}): string {
  return renderToStaticMarkup(
    <LocationView
      status={status}
      query="kenmore"
      radiusM={400}
      places={[]}
      survey={null}
      onQueryChange={noop}
      onRadiusChange={noop}
      onSearch={noop}
      onSurvey={noop}
      onLoad={noop}
      onRetry={noop}
      {...extra}
    />,
  );
}

const disabledButtons = (markup: string) => markup.match(/<button[^>]*disabled=""[^>]*>/g)?.length ?? 0;

describe('LocationPanel', () => {
  it('starts idle with a labelled search form, 400 m radius, live status and attribution', () => {
    const markup = renderToStaticMarkup(<LocationPanel bridgeUrl="ws://127.0.0.1:8765/ws" onLoad={noop} />);
    expect(markup).toContain('role="search"');
    expect(markup).toContain('Place or address');
    expect(markup).toContain('Search radius');
    expect(markup.match(/<option/g)).toHaveLength(3);
    expect(markup).toContain('<option value="400" selected="">400 m</option>');
    expect(markup).toContain('aria-live="polite"');
    expect(markup).toContain('Search for a place');
    expect(markup).toContain('href="https://www.openstreetmap.org/copyright"');
    expect(markup).toContain('© OpenStreetMap contributors (ODbL)');
    expect(markup).toContain('Approach centrelines come from OSM tags; demand is estimated from road class.');
  });

  it('disables every action while busy', () => {
    for (const status of [{ kind: 'searching' }, { kind: 'surveying', place: place.label }, { kind: 'loading', junctionId: 'n1', name: 'Beacon' }] as LocationStatus[]) {
      const markup = view(status, { places: [place], survey });
      // search + 1 place + 2 junctions
      expect(disabledButtons(markup)).toBe(4);
    }
    expect(view({ kind: 'searching' })).toContain('Searching places…');
    expect(view({ kind: 'surveying', place: place.label })).toContain('within 400 m of Kenmore Square, Boston');
    expect(view({ kind: 'loading', junctionId: 'n1', name: 'Beacon' }, { survey })).toContain('Loading…');
  });

  it('lists places with a Find intersections action, or says none matched', () => {
    const markup = view({ kind: 'places' }, { places: [place] });
    expect(markup).toContain('aria-label="Places"');
    expect(markup).toContain('<ul class="location-list"><li>');
    expect(markup).toContain('Kenmore Square, Boston');
    expect(markup).toContain('Find intersections');
    expect(disabledButtons(markup)).toBe(0);
    expect(view({ kind: 'no-places', query: 'nowhere' })).toContain('No places match “nowhere”.');
  });

  it('lists junctions with approaches, classes, distance and a signal badge', () => {
    const markup = view({ kind: 'junctions' }, { places: [place], survey });
    expect(markup).toContain('2 intersections found.');
    expect(markup).toContain('Beacon St &amp; Brookline Ave');
    expect(markup).toContain('4 approaches · primary, secondary · 62 m away');
    expect(markup).toContain('Junction n2');
    expect(markup.match(/>Signals</g)).toHaveLength(1);
    expect(markup.match(/>Load this intersection</g)).toHaveLength(2);
    expect(markup).toContain('aria-label="Load this intersection: Beacon St &amp; Brookline Ave"');
  });

  it('shows the empty-survey, loaded and error-with-retry states', () => {
    expect(view({ kind: 'no-junctions' })).toContain('No intersection with 3 or more approaches in this radius');
    expect(view({ kind: 'loaded', name: 'Beacon St' })).toContain('Loaded Beacon St from OpenStreetMap');
    const error = view({ kind: 'error', message: 'osm_unavailable: Overpass busy' });
    expect(error).toContain('osm_unavailable: Overpass busy');
    expect(error).toContain('Retry');
    expect(view({ kind: 'idle' })).not.toContain('Retry');
  });
});

describe('location in the workspace', () => {
  it('adds a Location tab to the sidebar and the inspector', () => {
    const markup = renderToStaticMarkup(<App />);
    expect(markup.match(/<span>Location<\/span>/g)).toHaveLength(2);
    expect(markup).toContain('id="tab-location"');
  });

  it('names a loaded scenario with its OpenStreetMap source and note', () => {
    const markup = renderToStaticMarkup(
      <ScenarioSourceLine
        name="Beacon St"
        source={{ ...source, junctionId: 'n1', lat: 42.349, lon: -71.095, wayIds: ['w1'], note: 'Lane counts from OSM lanes tags.' }}
      />,
    );
    expect(markup).toContain('Beacon St · <a href="https://www.openstreetmap.org/node/1"');
    expect(markup).toContain('OpenStreetMap (ODbL)');
    expect(markup).toContain('Source and assumptions');
    expect(markup).toContain('Lane counts from OSM lanes tags');
  });
});
