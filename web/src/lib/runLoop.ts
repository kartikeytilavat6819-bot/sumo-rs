/**
 * The edit -> run -> compare loop.
 *
 * The panels edit a `Design` (cross-section + demand). A run turns the design
 * into a new revision of the loaded P10 scenario document (`buildScenario`),
 * POSTs it to the bridge's `/run`, and the bridge recompiles the network,
 * restarts SUMO and streams the new run over the existing WebSocket.
 * The UI never edits SUMO XML; the bridge validates and rejects with P10
 * `path: message` issues.
 */
import type { CrossSection, DemandSettings } from '../types';
import type { BridgeRunStatus } from './bridge';
import { BIKE_LANE_WIDTH_M, BUS_LANE_WIDTH_M } from './crossSection';

export interface ScenarioLane {
  id: string;
  use: string;
  direction: string;
  width_m: number;
  [key: string]: unknown;
}

export interface ScenarioEdge {
  id: string;
  lanes: ScenarioLane[];
  [key: string]: unknown;
}

export interface ScenarioFlow {
  id: string;
  vehicle_type: string;
  count: number;
  start_s: number;
  interval_s: number;
  [key: string]: unknown;
}

/** The P10 scenario fields the editor reads; every other field passes through untouched. */
export interface ScenarioDocument {
  schema_version: 1;
  id: string;
  revision: number;
  name: string;
  road: { nodes: unknown[]; edges: ScenarioEdge[]; [key: string]: unknown };
  demand: { flows: ScenarioFlow[]; [key: string]: unknown };
  simulation: { begin_s: number; end_s: number; step_s: number; random_seed: number };
  [key: string]: unknown;
}

/** Per-edge cross-sections that differ from the default, by edge id. Their sidewalk width is ignored. */
export type ApproachOverrides = Record<string, CrossSection>;

export interface Design {
  /** The default for every approach without an override. */
  crossSection: CrossSection;
  approaches?: ApproachOverrides;
  demand: DemandSettings;
}

export interface ValidationIssue {
  path: string;
  message: string;
}

/** A rejected scenario file or run request; `issues` are shown as `path: message`. */
export class RunRequestError extends Error {
  readonly code: string;
  readonly issues: ValidationIssue[];

  constructor(code: string, message: string, issues: ValidationIssue[] = []) {
    super(message);
    this.name = 'RunRequestError';
    this.code = code;
    this.issues = issues;
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/**
 * Shape check of a loaded scenario file, so the editor cannot crash on it.
 * Value rules (positive widths, resolvable ids, ...) are the bridge's job.
 */
export function parseScenarioDocument(value: unknown): ScenarioDocument {
  const issues: ValidationIssue[] = [];
  const need = (ok: boolean, path: string, message: string) => {
    if (!ok) issues.push({ path, message });
    return ok;
  };
  if (!need(isRecord(value), '', 'scenario must be a JSON object')) {
    throw new RunRequestError('invalid_scenario', 'Not a scenario document', issues);
  }
  const doc = value as Record<string, unknown>;
  need(doc.schema_version === 1, 'schema_version', 'must be 1');
  need(typeof doc.id === 'string', 'id', 'must be a string');
  need(Number.isInteger(doc.revision) && (doc.revision as number) >= 1, 'revision', 'must be an integer >= 1');
  const road = doc.road;
  if (need(isRecord(road) && Array.isArray(road.edges), 'road.edges', 'must be a list')) {
    (road as { edges: unknown[] }).edges.forEach((edge, index) =>
      need(isRecord(edge) && Array.isArray(edge.lanes), `road.edges[${index}].lanes`, 'must be a list'),
    );
  }
  const demand = doc.demand;
  if (need(isRecord(demand) && Array.isArray(demand.flows), 'demand.flows', 'must be a list')) {
    (demand as { flows: unknown[] }).flows.forEach((flow, index) =>
      need(isRecord(flow), `demand.flows[${index}]`, 'must be an object'),
    );
  }
  need(isRecord(doc.simulation), 'simulation', 'must be an object');
  if (issues.length > 0) {
    throw new RunRequestError('invalid_scenario', `The scenario has ${issues.length} problem(s)`, issues);
  }
  return doc as unknown as ScenarioDocument;
}

const isGeneral = (lane: ScenarioLane) => lane.use !== 'bus' && lane.use !== 'bicycle';

/** Vehicles per hour of the active flows of one vehicle type. */
export function hourlyVolume(flows: ScenarioFlow[], vehicleType: string): number {
  return flows
    .filter((flow) => flow.vehicle_type === vehicleType && flow.count > 0 && flow.interval_s > 0)
    .reduce((total, flow) => total + 3600 / flow.interval_s, 0);
}

/**
 * The panel design a scenario document expresses. The sidewalk is not in the
 * P10 model (MVP gap G2), so its width is carried from the caller.
 */
export function designFromScenario(doc: ScenarioDocument, sidewalkWidthM: number): Design {
  const sections = doc.road.edges.map((edge) => edgeSection(edge, sidewalkWidthM));
  // The most common general lane count is the default; ties go to the earlier edge.
  const counts = new Map<number, number>();
  for (const section of sections) counts.set(section.lanesPerDirection, (counts.get(section.lanesPerDirection) ?? 0) + 1);
  const modal = sections.reduce<CrossSection | undefined>(
    (best, section) => (best === undefined || counts.get(section.lanesPerDirection)! > counts.get(best.lanesPerDirection)! ? section : best),
    undefined,
  );
  const crossSection = modal ?? edgeSection({ id: '', lanes: [] }, sidewalkWidthM);
  const approaches: ApproachOverrides = {};
  doc.road.edges.forEach((edge, index) => {
    if (!sameRoad(sections[index], crossSection)) approaches[edge.id] = sections[index];
  });
  return {
    crossSection,
    approaches,
    demand: {
      passengerVehiclesPerHour: Math.round(hourlyVolume(doc.demand.flows, 'passenger')),
      busesPerHour: Math.round(hourlyVolume(doc.demand.flows, 'bus')),
    },
  };
}

/** The cross-section one edge has today. */
function edgeSection(edge: ScenarioEdge, sidewalkWidthM: number): CrossSection {
  const general = edge.lanes.filter(isGeneral);
  return {
    lanesPerDirection: general.length,
    laneWidthM: general[0]?.width_m ?? 3.5,
    sidewalkWidthM,
    busLane: edge.lanes.some((lane) => lane.use === 'bus'),
    bikeLane: edge.lanes.some((lane) => lane.use === 'bicycle'),
  };
}

/** The cross-section `design` gives one edge: its override, else the default. */
export function approachSection(design: Pick<Design, 'crossSection' | 'approaches'>, edgeId: string): CrossSection {
  const override = design.approaches?.[edgeId];
  return override ? { ...override, sidewalkWidthM: design.crossSection.sidewalkWidthM } : design.crossSection;
}

/** `overrides` with edge `edgeId` set to `section`; a section equal to the default drops the override. */
export function withApproach(
  overrides: ApproachOverrides,
  defaultSection: CrossSection,
  edgeId: string,
  section: CrossSection | null,
): ApproachOverrides {
  const { [edgeId]: _dropped, ...rest } = overrides;
  return section === null || sameRoad(section, defaultSection) ? rest : { ...rest, [edgeId]: section };
}

/** Panel label of one edge: its name, else `Approach N (id)`. */
export function approachLabel(edge: ScenarioEdge, index: number): string {
  return typeof edge.name === 'string' && edge.name.trim() !== '' ? edge.name : `Approach ${index + 1} (${edge.id})`;
}

/**
 * Same simulated design. The sidewalk is not in the scenario model (G2), so it never makes results stale.
 * Overrides compare by the section each edge ends up with, so one equal to the default is no change.
 */
export function sameDesign(left: Design, right: Design): boolean {
  const edgeIds = new Set([...Object.keys(left.approaches ?? {}), ...Object.keys(right.approaches ?? {})]);
  return (
    sameRoad(left.crossSection, right.crossSection) &&
    [...edgeIds].every((id) => sameRoad(approachSection(left, id), approachSection(right, id))) &&
    left.demand.passengerVehiclesPerHour === right.demand.passengerVehiclesPerHour &&
    left.demand.busesPerHour === right.demand.busesPerHour
  );
}

export function sameRoad(left: CrossSection, right: CrossSection): boolean {
  return (
    left.lanesPerDirection === right.lanesPerDirection &&
    left.laneWidthM === right.laneWidthM &&
    left.busLane === right.busLane &&
    left.bikeLane === right.bikeLane
  );
}

/** Lanes of one edge for a design; SUMO lane 0 is the rightmost (curb) lane. */
function designLanes(edge: ScenarioEdge, crossSection: CrossSection): ScenarioLane[] {
  const template = edge.lanes.find(isGeneral) ?? { id: '', use: 'general', direction: 'forward', width_m: 3.5 };
  const existing = (use: string) => edge.lanes.find((lane) => lane.use === use);
  const lanes: ScenarioLane[] = [];
  if (crossSection.bikeLane) {
    const bike = existing('bicycle');
    lanes.push({ ...template, ...bike, use: 'bicycle', width_m: bike?.width_m ?? BIKE_LANE_WIDTH_M });
  }
  if (crossSection.busLane) {
    const bus = existing('bus');
    lanes.push({ ...template, ...bus, use: 'bus', width_m: bus?.width_m ?? BUS_LANE_WIDTH_M });
  }
  for (let index = 0; index < crossSection.lanesPerDirection; index += 1) {
    lanes.push({ ...template, width_m: crossSection.laneWidthM });
  }
  return lanes.map((lane, index) => ({ ...lane, id: `${edge.id}_${index}` }));
}

/** Rescale every flow of one type so the type totals `target` veh/h; each flow keeps its window. */
function scaleFlows(flows: ScenarioFlow[], vehicleType: string, target: number, notes: string[]): ScenarioFlow[] {
  const current = hourlyVolume(flows, vehicleType);
  if (Math.round(current) === target) return flows;
  if (current <= 0) {
    // shortcut: a type with no flow has no origin/destination to copy; upgrade with an OD-matrix editor (MVP flow 4).
    if (target > 0) notes.push(`No ${vehicleType} flow in the scenario to scale; ${vehicleType} demand is unchanged.`);
    return flows;
  }
  const scaled: ScenarioFlow[] = [];
  for (const flow of flows) {
    if (flow.vehicle_type !== vehicleType || flow.count <= 0 || flow.interval_s <= 0) {
      scaled.push(flow);
      continue;
    }
    const rate = (3600 / flow.interval_s) * (target / current);
    if (rate <= 0) continue; // zero demand drops the flow; it is never sent as count 0
    const windowS = flow.count * flow.interval_s;
    const interval = 3600 / rate;
    scaled.push({ ...flow, interval_s: interval, count: Math.max(1, Math.round(windowS / interval)) });
  }
  return scaled;
}

export interface BuiltScenario {
  document: ScenarioDocument;
  /** What the design asked for that the scenario model cannot carry. */
  notes: string[];
}

/**
 * A new revision of `base` carrying `design`. Parts the design did not change
 * are copied verbatim, so only edited fields differ. `base` is never mutated.
 */
export function buildScenario(base: ScenarioDocument, design: Design, revision: number): BuiltScenario {
  const document = structuredClone(base) as ScenarioDocument;
  document.revision = revision;
  const notes: string[] = [];
  const baseDesign = designFromScenario(base, design.crossSection.sidewalkWidthM);
  // Only edges whose section changed get new lanes; the rest stay verbatim.
  document.road.edges = document.road.edges.map((edge) => {
    const section = approachSection(design, edge.id);
    return sameRoad(section, approachSection(baseDesign, edge.id)) ? edge : { ...edge, lanes: designLanes(edge, section) };
  });
  let flows = document.demand.flows;
  flows = scaleFlows(flows, 'passenger', design.demand.passengerVehiclesPerHour, notes);
  flows = scaleFlows(flows, 'bus', design.demand.busesPerHour, notes);
  document.demand.flows = flows;
  return { document, notes };
}

// ---------------------------------------------------------------------------
// Bridge HTTP: GET /scenario, POST /run

/** `http://host:port<path>` for the WebSocket URL the app already uses (`ws://host:port/ws`). */
export function bridgeHttpUrl(bridgeUrl: string, path: string): string {
  const http = bridgeUrl.trim().replace(/\/+$/, '').replace(/^ws(s?):\/\//i, 'http$1://');
  return `${http.replace(/\/ws$/, '')}${path}`;
}

async function failure(response: Response): Promise<RunRequestError> {
  let body: unknown;
  try {
    body = await response.json();
  } catch {
    return new RunRequestError('bad_response', `Simulation answered ${response.status} without a JSON error`);
  }
  if (isRecord(body) && isRecord(body.error)) {
    const { code, message, issues } = body.error;
    return new RunRequestError(
      typeof code === 'string' ? code : 'unknown',
      typeof message === 'string' ? message : `Simulation answered ${response.status}`,
      Array.isArray(issues)
        ? issues.filter(isRecord).map((issue) => ({ path: String(issue.path ?? ''), message: String(issue.message ?? '') }))
        : [],
    );
  }
  return new RunRequestError('bad_response', `Simulation answered ${response.status}`);
}

async function call(fetchImpl: typeof fetch, url: string, init?: RequestInit): Promise<unknown> {
  let response: Response;
  try {
    response = await fetchImpl(url, init);
  } catch (error) {
    throw new RunRequestError('unreachable', `Could not reach ${url}: ${error instanceof Error ? error.message : String(error)}`);
  }
  if (!response.ok) throw await failure(response);
  return response.json();
}

export interface ActiveScenario {
  scenario: ScenarioDocument;
  scenarioHash: string | null;
}

export async function fetchActiveScenario(bridgeUrl: string, fetchImpl: typeof fetch = fetch): Promise<ActiveScenario> {
  const body = await call(fetchImpl, bridgeHttpUrl(bridgeUrl, '/scenario'), { headers: { Accept: 'application/json' } });
  if (!isRecord(body)) throw new RunRequestError('bad_response', 'GET /scenario did not return an object');
  return {
    scenario: parseScenarioDocument(body.scenario),
    scenarioHash: typeof body.scenarioHash === 'string' ? body.scenarioHash : null,
  };
}

export interface RunAccepted {
  scenarioHash: string;
  revision: number;
}

/** Ask the bridge to compile `document` and restart SUMO on it. Resolves once the new run started. */
export async function requestRun(
  bridgeUrl: string,
  document: ScenarioDocument,
  fetchImpl: typeof fetch = fetch,
): Promise<RunAccepted> {
  const body = await call(fetchImpl, bridgeHttpUrl(bridgeUrl, '/run'), {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
    body: JSON.stringify({ scenario: document }),
  });
  if (!isRecord(body) || typeof body.scenarioHash !== 'string' || typeof body.revision !== 'number') {
    throw new RunRequestError('bad_response', 'POST /run did not return scenarioHash and revision');
  }
  return { scenarioHash: body.scenarioHash, revision: body.revision };
}

// ---------------------------------------------------------------------------
// Run state shown on the one primary button

/** The run the bridge is (or was last) executing, as the UI knows it. */
export interface RunRecord {
  revision: number;
  design: Design;
  scenarioHash: string | null;
  /** False for the run the bridge was started with: it waits paused until the UI asks. */
  requested: boolean;
}

export type RequestState =
  | { state: 'idle' }
  | { state: 'building' }
  | { state: 'failed'; error: RunRequestError };

export type RunPhase = 'no-scenario' | 'ready' | 'building' | 'starting' | 'running' | 'current' | 'failed';

export function runPhase(
  hasScenario: boolean,
  request: RequestState,
  lastRun: RunRecord | null,
  edited: boolean,
  run: BridgeRunStatus | null,
): RunPhase {
  if (!hasScenario) return 'no-scenario';
  if (request.state === 'building') return 'building';
  if (request.state === 'failed') return 'failed';
  if (edited || lastRun === null || !lastRun.requested) return 'ready';
  // Until the bridge reports the new run, the status on screen is the old one.
  if (run === null || (lastRun.scenarioHash !== null && run.scenarioHash !== lastRun.scenarioHash)) return 'starting';
  if (run.state === 'error') return 'failed';
  if (run.state === 'loading') return 'starting';
  if (run.state === 'finished') return 'current';
  return 'running';
}

/** Share of the run window simulated, 0..1; null before a status frame. */
export function runProgress(run: BridgeRunStatus | null): number | null {
  if (run === null || run.endTimeMs <= run.beginTimeMs) return null;
  return Math.min(1, Math.max(0, (run.simTimeMs - run.beginTimeMs) / (run.endTimeMs - run.beginTimeMs)));
}

export function runButtonLabel(phase: RunPhase, progress: number | null, isBaselineDesign: boolean): string {
  switch (phase) {
    case 'no-scenario':
      return 'Run experiment';
    case 'ready':
      return isBaselineDesign ? 'Run baseline' : 'Run experiment';
    case 'building':
      return 'Building network…';
    case 'starting':
      return 'Starting simulation…';
    case 'running':
      return `Running ${Math.floor((progress ?? 0) * 100)}%`;
    case 'current':
      return 'Results current';
    case 'failed':
      return 'Retry run';
  }
}

export function runButtonEnabled(phase: RunPhase): boolean {
  return phase === 'ready' || phase === 'failed';
}
