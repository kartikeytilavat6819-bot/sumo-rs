/**
 * Location picker client: geocode a place, survey its OSM intersections, and
 * turn one junction into a P10 scenario. The bridge does the OSM work; the
 * browser only parses its answers strictly so a bad body never reaches the UI.
 */
import { RunRequestError, bridgeHttpUrl, parseScenarioDocument, type ScenarioDocument } from './runLoop';

export interface PlaceResult {
  label: string;
  lat: number;
  lon: number;
}

export interface SurveyJunction {
  id: string;
  lat: number;
  lon: number;
  name: string;
  approaches: number;
  classes: string[];
  distanceM: number;
  signals: boolean;
}

export interface OsmSource {
  provider: 'OpenStreetMap';
  license: 'ODbL-1.0';
  url: string;
  fetchedAt: string;
}

export interface Survey {
  surveyId: string;
  junctions: SurveyJunction[];
  source: OsmSource;
}

export interface ScenarioSource extends OsmSource {
  junctionId: string;
  lat: number;
  lon: number;
  wayIds: string[];
  note: string;
}

export interface LocationScenario {
  scenario: ScenarioDocument;
  source: ScenarioSource;
}

export class LocationRequestError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = 'LocationRequestError';
    this.code = code;
  }
}

type Json = Record<string, unknown>;

const isRecord = (value: unknown): value is Json =>
  typeof value === 'object' && value !== null && !Array.isArray(value);
const isNumber = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value);
const isString = (value: unknown): value is string => typeof value === 'string';
const isStringList = (value: unknown): value is string[] => Array.isArray(value) && value.every(isString);

function bad(what: string): LocationRequestError {
  return new LocationRequestError('bad_response', `${what} had an unexpected shape`);
}

async function post(bridgeUrl: string, path: string, payload: unknown, fetchImpl: typeof fetch): Promise<unknown> {
  const url = bridgeHttpUrl(bridgeUrl, path);
  let response: Response;
  try {
    response = await fetchImpl(url, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
      body: JSON.stringify(payload),
    });
  } catch (error) {
    throw new LocationRequestError('unreachable', `Could not reach ${url}: ${error instanceof Error ? error.message : String(error)}`);
  }
  let body: unknown;
  try {
    body = await response.json();
  } catch {
    throw new LocationRequestError('bad_response', `POST ${path} answered ${response.status} without JSON`);
  }
  if (!response.ok) {
    const error = isRecord(body) && isRecord(body.error) ? body.error : null;
    throw new LocationRequestError(
      isString(error?.code) ? error.code : 'bad_response',
      isString(error?.message) ? error.message : `POST ${path} answered ${response.status}`,
    );
  }
  return body;
}

function parseSource(value: unknown, what: string): OsmSource {
  if (
    !isRecord(value) ||
    value.provider !== 'OpenStreetMap' ||
    value.license !== 'ODbL-1.0' ||
    !isString(value.url) ||
    !isString(value.fetchedAt)
  ) {
    throw bad(`${what} source`);
  }
  return { provider: value.provider, license: value.license, url: value.url, fetchedAt: value.fetchedAt };
}

export async function searchPlaces(bridgeUrl: string, query: string, fetchImpl: typeof fetch = fetch): Promise<PlaceResult[]> {
  const body = await post(bridgeUrl, '/location/search', { query }, fetchImpl);
  if (!isRecord(body) || !Array.isArray(body.results)) throw bad('POST /location/search');
  return body.results.map((place) => {
    if (!isRecord(place) || !isString(place.label) || !isNumber(place.lat) || !isNumber(place.lon)) {
      throw bad('A place result');
    }
    return { label: place.label, lat: place.lat, lon: place.lon };
  });
}

export async function surveyIntersections(
  bridgeUrl: string,
  lat: number,
  lon: number,
  radiusM: number,
  fetchImpl: typeof fetch = fetch,
): Promise<Survey> {
  const body = await post(bridgeUrl, '/location/survey', { lat, lon, radius_m: radiusM }, fetchImpl);
  if (!isRecord(body) || !isString(body.surveyId) || !Array.isArray(body.junctions)) throw bad('POST /location/survey');
  const junctions = body.junctions.map((j): SurveyJunction => {
    if (
      !isRecord(j) ||
      !isString(j.id) ||
      !isNumber(j.lat) ||
      !isNumber(j.lon) ||
      !isString(j.name) ||
      !Number.isInteger(j.approaches) ||
      !isStringList(j.classes) ||
      !isNumber(j.distanceM) ||
      typeof j.signals !== 'boolean'
    ) {
      throw bad('A surveyed junction');
    }
    return {
      id: j.id,
      lat: j.lat,
      lon: j.lon,
      name: j.name,
      approaches: j.approaches as number,
      classes: j.classes,
      distanceM: j.distanceM,
      signals: j.signals,
    };
  });
  return { surveyId: body.surveyId, junctions, source: parseSource(body.source, 'The survey') };
}

export async function fetchLocationScenario(
  bridgeUrl: string,
  surveyId: string,
  junctionId: string,
  label?: string,
  fetchImpl: typeof fetch = fetch,
): Promise<LocationScenario> {
  const payload = label === undefined ? { surveyId, junctionId } : { surveyId, junctionId, label };
  const body = await post(bridgeUrl, '/location/scenario', payload, fetchImpl);
  if (!isRecord(body)) throw bad('POST /location/scenario');
  let scenario: ScenarioDocument;
  try {
    scenario = parseScenarioDocument(body.scenario);
  } catch (error) {
    const issues = error instanceof RunRequestError ? error.issues.map((i) => `${i.path}: ${i.message}`).join('; ') : '';
    throw new LocationRequestError('invalid_scenario', `The OSM scenario is not valid${issues ? `: ${issues}` : ''}`);
  }
  const src = body.source;
  const base = parseSource(src, 'The scenario');
  if (
    !isRecord(src) ||
    !isString(src.junctionId) ||
    !isNumber(src.lat) ||
    !isNumber(src.lon) ||
    !isStringList(src.wayIds) ||
    !isString(src.note)
  ) {
    throw bad('The scenario source');
  }
  return {
    scenario,
    source: { ...base, junctionId: src.junctionId, lat: src.lat, lon: src.lon, wayIds: src.wayIds, note: src.note },
  };
}
