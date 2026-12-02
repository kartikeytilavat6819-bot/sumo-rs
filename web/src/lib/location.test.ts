import { describe, expect, it, vi } from 'vitest';
import { LocationRequestError, fetchLocationScenario, searchPlaces, surveyIntersections } from './location';

const BRIDGE = 'ws://127.0.0.1:8765/ws';

function fakeFetch(status: number, body: unknown) {
  return vi.fn(async (_url: string | URL | Request, _init?: RequestInit) =>
    new Response(typeof body === 'string' ? body : JSON.stringify(body), { status }),
  );
}

const source = { provider: 'OpenStreetMap', license: 'ODbL-1.0', url: 'https://www.openstreetmap.org/node/1', fetchedAt: '2026-12-01T00:00:00Z' };
const junction = { id: 'n1', lat: 42.3, lon: -71.1, name: 'Main St & Elm St', approaches: 4, classes: ['primary'], distanceM: 120.4, signals: true };
const scenario = {
  schema_version: 1,
  id: 'osm-n1',
  revision: 1,
  name: 'Main St & Elm St',
  road: { nodes: [], edges: [{ id: 'a', lanes: [] }] },
  demand: { flows: [] },
  simulation: { begin_s: 0, end_s: 600, step_s: 1, random_seed: 42 },
};
const scenarioSource = { ...source, junctionId: 'n1', lat: 42.3, lon: -71.1, wayIds: ['w1', 'w2'], note: 'Lane counts from OSM lanes tags.' };

async function rejection(promise: Promise<unknown>): Promise<LocationRequestError> {
  const error = await promise.then(() => null, (e: unknown) => e);
  expect(error).toBeInstanceOf(LocationRequestError);
  return error as LocationRequestError;
}

describe('searchPlaces', () => {
  it('POSTs the query to the bridge over http and parses results', async () => {
    const fetchImpl = fakeFetch(200, { results: [{ label: 'Kenmore Square', lat: 42.35, lon: -71.09 }] });
    await expect(searchPlaces(BRIDGE, 'kenmore', fetchImpl)).resolves.toEqual([{ label: 'Kenmore Square', lat: 42.35, lon: -71.09 }]);
    const [url, init] = fetchImpl.mock.calls[0];
    expect(url).toBe('http://127.0.0.1:8765/location/search');
    expect(init?.method).toBe('POST');
    expect(JSON.parse(String(init?.body))).toEqual({ query: 'kenmore' });
  });

  it('carries the bridge error code and message', async () => {
    const error = await rejection(
      searchPlaces(BRIDGE, 'x', fakeFetch(502, { error: { code: 'geocoder_unavailable', message: 'Nominatim timed out' } })),
    );
    expect(error.code).toBe('geocoder_unavailable');
    expect(error.message).toBe('Nominatim timed out');
    expect((await rejection(searchPlaces(BRIDGE, '', fakeFetch(400, { error: { code: 'bad_query', message: 'empty' } })))).code).toBe('bad_query');
  });

  it('rejects malformed bodies, non-JSON errors and network failures', async () => {
    expect((await rejection(searchPlaces(BRIDGE, 'x', fakeFetch(200, { results: [{ label: 'A', lat: '1', lon: 2 }] })))).code).toBe('bad_response');
    expect((await rejection(searchPlaces(BRIDGE, 'x', fakeFetch(200, { places: [] })))).code).toBe('bad_response');
    expect((await rejection(searchPlaces(BRIDGE, 'x', fakeFetch(500, '<html>oops</html>')))).code).toBe('bad_response');
    const down = vi.fn(async () => {
      throw new TypeError('Failed to fetch');
    });
    expect((await rejection(searchPlaces(BRIDGE, 'x', down))).code).toBe('unreachable');
  });
});

describe('surveyIntersections', () => {
  it('sends radius_m and parses junctions and the OSM source', async () => {
    const fetchImpl = fakeFetch(200, { surveyId: 's1', junctions: [junction], source });
    const survey = await surveyIntersections(BRIDGE, 42.3, -71.1, 400, fetchImpl);
    expect(survey).toEqual({ surveyId: 's1', junctions: [junction], source });
    expect(fetchImpl.mock.calls[0][0]).toBe('http://127.0.0.1:8765/location/survey');
    expect(JSON.parse(String(fetchImpl.mock.calls[0][1]?.body))).toEqual({ lat: 42.3, lon: -71.1, radius_m: 400 });
  });

  it('surfaces osm_unavailable and rejects a malformed junction or source', async () => {
    const down = await rejection(
      surveyIntersections(BRIDGE, 0, 0, 400, fakeFetch(503, { error: { code: 'osm_unavailable', message: 'Overpass busy' } })),
    );
    expect(down.code).toBe('osm_unavailable');
    const noSignals = { ...junction, signals: 'yes' };
    expect((await rejection(surveyIntersections(BRIDGE, 0, 0, 400, fakeFetch(200, { surveyId: 's1', junctions: [noSignals], source })))).code).toBe('bad_response');
    const wrongLicense = { ...source, license: 'CC-BY' };
    expect((await rejection(surveyIntersections(BRIDGE, 0, 0, 400, fakeFetch(200, { surveyId: 's1', junctions: [], source: wrongLicense })))).code).toBe('bad_response');
  });
});

describe('fetchLocationScenario', () => {
  it('returns the parsed scenario and its provenance', async () => {
    const fetchImpl = fakeFetch(200, { scenario, source: scenarioSource });
    const loaded = await fetchLocationScenario(BRIDGE, 's1', 'n1', 'Main St & Elm St', fetchImpl);
    expect(loaded.scenario.name).toBe('Main St & Elm St');
    expect(loaded.source).toEqual(scenarioSource);
    expect(fetchImpl.mock.calls[0][0]).toBe('http://127.0.0.1:8765/location/scenario');
    expect(JSON.parse(String(fetchImpl.mock.calls[0][1]?.body))).toEqual({ surveyId: 's1', junctionId: 'n1', label: 'Main St & Elm St' });
  });

  it('omits an absent label', async () => {
    const fetchImpl = fakeFetch(200, { scenario, source: scenarioSource });
    await fetchLocationScenario(BRIDGE, 's1', 'n1', undefined, fetchImpl);
    expect(JSON.parse(String(fetchImpl.mock.calls[0][1]?.body))).toEqual({ surveyId: 's1', junctionId: 'n1' });
  });

  it('surfaces unknown_survey / unknown_junction and rejects an invalid scenario or source', async () => {
    for (const code of ['unknown_survey', 'unknown_junction']) {
      const error = await rejection(fetchLocationScenario(BRIDGE, 's1', 'n1', undefined, fakeFetch(404, { error: { code, message: 'gone' } })));
      expect(error.code).toBe(code);
    }
    const invalid = await rejection(
      fetchLocationScenario(BRIDGE, 's1', 'n1', undefined, fakeFetch(200, { scenario: { ...scenario, schema_version: 2 }, source: scenarioSource })),
    );
    expect(invalid.code).toBe('invalid_scenario');
    expect(invalid.message).toContain('schema_version');
    const noWays = { ...scenarioSource, wayIds: 'w1' };
    expect((await rejection(fetchLocationScenario(BRIDGE, 's1', 'n1', undefined, fakeFetch(200, { scenario, source: noWays })))).code).toBe('bad_response');
  });
});
