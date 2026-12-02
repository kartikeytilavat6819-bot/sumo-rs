import { useRef, useState, type FormEvent } from 'react';
import {
  LocationRequestError,
  fetchLocationScenario,
  searchPlaces,
  surveyIntersections,
  type PlaceResult,
  type ScenarioSource,
  type Survey,
  type SurveyJunction,
} from '../lib/location';
import type { ScenarioDocument } from '../lib/runLoop';
import { Icon } from './Icon';

export const RADIUS_OPTIONS_M = [200, 400, 800] as const;

export type LocationStatus =
  | { kind: 'idle' }
  | { kind: 'searching' }
  | { kind: 'no-places'; query: string }
  | { kind: 'places' }
  | { kind: 'surveying'; place: string }
  | { kind: 'no-junctions' }
  | { kind: 'junctions' }
  | { kind: 'loading'; junctionId: string; name: string }
  | { kind: 'loaded'; name: string }
  | { kind: 'error'; message: string };

const junctionName = (junction: SurveyJunction) => junction.name || `Junction ${junction.id}`;

function statusText(status: LocationStatus, places: number, survey: Survey | null, radiusM: number): string {
  switch (status.kind) {
    case 'idle':
      return 'Search for a place, then pick an intersection near it.';
    case 'searching':
      return 'Searching places…';
    case 'no-places':
      return `No places match “${status.query}”.`;
    case 'places':
      return `${places} place${places === 1 ? '' : 's'} found. Find the intersections near one.`;
    case 'surveying':
      return `Finding intersections within ${radiusM} m of ${status.place}…`;
    case 'no-junctions':
      return 'No intersection with 3 or more approaches in this radius';
    case 'junctions': {
      const count = survey?.junctions.length ?? 0;
      return `${count} intersection${count === 1 ? '' : 's'} found.`;
    }
    case 'loading':
      return `Loading ${status.name}…`;
    case 'loaded':
      return `Loaded ${status.name} from OpenStreetMap`;
    case 'error':
      return status.message;
  }
}

export interface LocationViewProps {
  status: LocationStatus;
  query: string;
  radiusM: number;
  places: PlaceResult[];
  survey: Survey | null;
  onQueryChange: (query: string) => void;
  onRadiusChange: (radiusM: number) => void;
  onSearch: () => void;
  onSurvey: (place: PlaceResult) => void;
  onLoad: (junction: SurveyJunction) => void;
  onRetry: () => void;
}

/** The location picker as a pure view of its state, so every state renders in a test. */
export function LocationView(props: LocationViewProps) {
  const { status, query, radiusM, places, survey } = props;
  const busy = status.kind === 'searching' || status.kind === 'surveying' || status.kind === 'loading';
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!busy && query.trim()) props.onSearch();
  };

  return (
    <div className="panel-stack">
      <div className="panel-intro">
        <span className="eyebrow">OpenStreetMap</span>
        <h2>Location</h2>
        <p>Pick a real intersection and load it as the scenario to run.</p>
      </div>

      <form className="location-search" onSubmit={submit} role="search" aria-label="Find a place">
        <label className="field">
          <span className="field-heading">Place or address</span>
          <input
            type="search"
            value={query}
            placeholder="e.g. Kenmore Square, Boston"
            onChange={(event) => props.onQueryChange(event.target.value)}
          />
        </label>
        <label className="field">
          <span className="field-heading">Search radius</span>
          <select value={radiusM} onChange={(event) => props.onRadiusChange(Number(event.target.value))}>
            {RADIUS_OPTIONS_M.map((radius) => (
              <option key={radius} value={radius}>{radius} m</option>
            ))}
          </select>
        </label>
        <button type="submit" className="button secondary" disabled={busy || !query.trim()}>
          Search
        </button>
      </form>

      <div className={status.kind === 'error' ? 'notice' : undefined}>
        <p className="fine-print" role="status" aria-live="polite">
          {statusText(status, places.length, survey, radiusM)}
        </p>
        {status.kind === 'error' && (
          <button type="button" className="button secondary" onClick={props.onRetry}>
            <Icon name="reset" size={14} /> Retry
          </button>
        )}
      </div>

      {places.length > 0 && (
        <section aria-label="Places">
          <ul className="location-list">
            {places.map((place) => (
              <li key={`${place.lat},${place.lon},${place.label}`}>
                <span className="location-title">{place.label}</span>
                <span className="fine-print">{place.lat.toFixed(5)}, {place.lon.toFixed(5)}</span>
                <button type="button" className="button secondary" disabled={busy} onClick={() => props.onSurvey(place)}>
                  Find intersections
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}

      {survey !== null && survey.junctions.length > 0 && (
        <section aria-label="Intersections">
          <ul className="location-list">
            {survey.junctions.map((junction) => (
              <li key={junction.id}>
                <span className="location-title">
                  {junctionName(junction)}
                  {junction.signals && <span className="status-badge status-ok">Signals</span>}
                </span>
                <span className="fine-print">
                  {junction.approaches} approaches · {junction.classes.join(', ') || 'unclassified'} ·{' '}
                  {Math.round(junction.distanceM)} m away
                </span>
                <button
                  type="button"
                  className="button secondary"
                  disabled={busy}
                  onClick={() => props.onLoad(junction)}
                  aria-label={`Load this intersection: ${junctionName(junction)}`}
                >
                  {status.kind === 'loading' && status.junctionId === junction.id ? 'Loading…' : 'Load this intersection'}
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}

      <p className="fine-print">
        Approach centrelines come from OSM tags; demand is estimated from road class.
      </p>
      <a className="standard-source-link" href="https://www.openstreetmap.org/copyright" target="_blank" rel="noreferrer">
        © OpenStreetMap contributors (ODbL) <Icon name="external" size={12} />
      </a>
    </div>
  );
}

interface LocationPanelProps {
  bridgeUrl: string;
  onLoad: (scenario: ScenarioDocument, source: ScenarioSource) => void;
  fetchImpl?: typeof fetch;
}

export function LocationPanel({ bridgeUrl, onLoad, fetchImpl = fetch }: LocationPanelProps) {
  const [status, setStatus] = useState<LocationStatus>({ kind: 'idle' });
  const [query, setQuery] = useState('');
  const [radiusM, setRadiusM] = useState(400);
  const [places, setPlaces] = useState<PlaceResult[]>([]);
  const [survey, setSurvey] = useState<Survey | null>(null);
  const lastAction = useRef<() => void>(() => {});

  const fail = (error: unknown) =>
    setStatus({
      kind: 'error',
      message: error instanceof LocationRequestError ? `${error.code}: ${error.message}` : String(error),
    });

  const search = () => {
    const text = query.trim();
    lastAction.current = search;
    setStatus({ kind: 'searching' });
    setPlaces([]);
    setSurvey(null);
    searchPlaces(bridgeUrl, text, fetchImpl).then((found) => {
      setPlaces(found);
      setStatus(found.length ? { kind: 'places' } : { kind: 'no-places', query: text });
    }, fail);
  };

  const findIntersections = (place: PlaceResult) => {
    lastAction.current = () => findIntersections(place);
    setStatus({ kind: 'surveying', place: place.label });
    setSurvey(null);
    surveyIntersections(bridgeUrl, place.lat, place.lon, radiusM, fetchImpl).then((found) => {
      setSurvey(found);
      setStatus(found.junctions.length ? { kind: 'junctions' } : { kind: 'no-junctions' });
    }, fail);
  };

  const load = (junction: SurveyJunction) => {
    if (survey === null) return;
    const name = junctionName(junction);
    lastAction.current = () => load(junction);
    setStatus({ kind: 'loading', junctionId: junction.id, name });
    fetchLocationScenario(bridgeUrl, survey.surveyId, junction.id, junction.name || undefined, fetchImpl).then(
      (loaded) => {
        onLoad(loaded.scenario, loaded.source);
        setStatus({ kind: 'loaded', name: loaded.scenario.name || name });
      },
      fail,
    );
  };

  return (
    <LocationView
      status={status}
      query={query}
      radiusM={radiusM}
      places={places}
      survey={survey}
      onQueryChange={setQuery}
      onRadiusChange={setRadiusM}
      onSearch={search}
      onSurvey={findIntersections}
      onLoad={load}
      onRetry={() => lastAction.current()}
    />
  );
}

/** "<scenario name> · OpenStreetMap (ODbL)" plus the bridge's note, shown under the run status. */
export function ScenarioSourceLine({ name, source }: { name: string; source: ScenarioSource }) {
  const clauses = (source.note ?? '')
    .split(/;\s*/)
    .map((clause) => clause.replace(/\.$/, '').trim())
    .filter(Boolean);
  return (
    <>
      <p className="fine-print">
        {name} · <a href={source.url} target="_blank" rel="noreferrer">OpenStreetMap (ODbL)</a>
        {clauses.length > 0 && (
          <details className="source-note">
            <summary>Source and assumptions</summary>
            <ul>
              {clauses.map((clause) => (
                <li key={clause}>{clause}</li>
              ))}
            </ul>
          </details>
        )}
      </p>
    </>
  );
}
