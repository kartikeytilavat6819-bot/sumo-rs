import { describe, expect, it, vi } from 'vitest';
import type { BridgeRunStatus } from './bridge';
import {
  RunRequestError,
  approachLabel,
  bridgeHttpUrl,
  buildScenario,
  designFromScenario,
  fetchActiveScenario,
  hourlyVolume,
  parseScenarioDocument,
  requestRun,
  runButtonEnabled,
  runButtonLabel,
  runPhase,
  runProgress,
  sameDesign,
  withApproach,
  type RunRecord,
  type ScenarioDocument,
} from './runLoop';

/** Two approaches of the bundled sample (tools/sumo_bridge/samples/ma-intersection.json). */
function sample(): ScenarioDocument {
  const lane = (id: string) => ({ id, use: 'general', direction: 'forward', width_m: 3.5 });
  return {
    schema_version: 1,
    id: 'ma-intersection',
    revision: 1,
    name: 'Synthetic Massachusetts-style signalized intersection',
    road: {
      nodes: [{ id: 'west' }, { id: 'center' }],
      edges: [
        { id: 'west_in', from_node: 'west', to_node: 'center', speed_limit_mps: 13.89, lanes: [lane('west_in_0'), lane('west_in_1')] },
        { id: 'east_out', from_node: 'center', to_node: 'west', speed_limit_mps: 13.89, lanes: [lane('east_out_0'), lane('east_out_1')] },
      ],
    },
    demand: {
      flows: [
        { id: 'eb', origin_edge: 'west_in', destination_edge: 'east_out', vehicle_type: 'passenger', count: 150, start_s: 0, interval_s: 4 },
        { id: 'wb', origin_edge: 'west_in', destination_edge: 'east_out', vehicle_type: 'passenger', count: 150, start_s: 0, interval_s: 4 },
        { id: 'eb-truck', origin_edge: 'west_in', destination_edge: 'east_out', vehicle_type: 'truck', count: 20, start_s: 10, interval_s: 25 },
        { id: 'eb-bus', origin_edge: 'west_in', destination_edge: 'east_out', vehicle_type: 'bus', count: 10, start_s: 5, interval_s: 50 },
      ],
    },
    signals: { plans: [] },
    transit: { stops: [], lines: [] },
    simulation: { begin_s: 0, end_s: 600, step_s: 1, random_seed: 42 },
  };
}

/** The panel's default section for `sample()` at a 2 m sidewalk. */
const PLAIN = {
  lanesPerDirection: 2,
  laneWidthM: 3.5,
  sidewalkPresent: true,
  sidewalkWidthM: 2,
  busLane: false,
  bikeLane: false,
  bikeFacility: 'painted',
  bikeBufferM: 0,
  medianType: 'none',
  medianWidthM: 0,
  curbPresent: false,
  curbHeightM: 0.15,
} as const;

const STATUS: BridgeRunStatus = {
  state: 'running',
  finished: false,
  simTimeMs: 150_000,
  beginTimeMs: 0,
  endTimeMs: 600_000,
  stepMs: 1_000,
  speed: 1,
  error: null,
  seed: 42,
  scenarioHash: 'abc',
};

describe('scenario design mapping', () => {
  it('reads the panel design from the document', () => {
    const design = designFromScenario(sample(), 2);
    expect(design.crossSection).toEqual(PLAIN);
    // 3600 / 4 s per passenger flow, two flows; one bus every 50 s.
    expect(design.demand).toEqual({ passengerVehiclesPerHour: 1800, busesPerHour: 72 });
    expect(hourlyVolume(sample().demand.flows, 'truck')).toBe(144);
  });

  it('an unchanged design copies the document, states the cross-section and bumps the revision', () => {
    const base = sample();
    const { document, notes } = buildScenario(base, designFromScenario(base, 2), 2);
    expect(notes).toEqual([]);
    const { cross_section, ...road } = document.road;
    expect({ ...document, revision: 1, road }).toEqual(base);
    expect(document.revision).toBe(2);
    // The default section now has a home in the document (MVP gap G2).
    expect(cross_section).toEqual({
      sidewalk: { left_present: true, left_width_m: 2, right_present: true, right_width_m: 2 },
      curb: { present: false },
    });
  });

  it('adds bus and bike lanes at the curb and renumbers lane ids; the base is not mutated', () => {
    const base = sample();
    const before = JSON.stringify(base);
    const design = designFromScenario(base, 2);
    design.crossSection = { ...design.crossSection, lanesPerDirection: 1, laneWidthM: 3.2, busLane: true, bikeLane: true };
    const { document } = buildScenario(base, design, 5);
    expect(JSON.stringify(base)).toBe(before);
    expect(document.road.edges[0].lanes).toEqual([
      { id: 'west_in_0', use: 'bicycle', direction: 'forward', width_m: 1.8, facility: 'painted' },
      { id: 'west_in_1', use: 'bus', direction: 'forward', width_m: 3.3 },
      { id: 'west_in_2', use: 'general', direction: 'forward', width_m: 3.2 },
    ]);
    // Round trip: the built document expresses the design it was built from.
    expect(sameDesign(designFromScenario(document, 2), design)).toBe(true);
  });

  it('scales passenger flows to the new hourly total, keeping each window; trucks untouched', () => {
    const base = sample();
    const design = designFromScenario(base, 2);
    design.demand = { passengerVehiclesPerHour: 900, busesPerHour: 72 };
    const flows = buildScenario(base, design, 2).document.demand.flows;
    expect(flows.map((flow) => [flow.id, flow.interval_s, flow.count])).toEqual([
      ['eb', 8, 75],
      ['wb', 8, 75],
      ['eb-truck', 25, 20],
      ['eb-bus', 50, 10],
    ]);
  });

  it('zero demand drops the flows instead of sending count 0', () => {
    const base = sample();
    const design = designFromScenario(base, 2);
    design.demand = { passengerVehiclesPerHour: 1800, busesPerHour: 0 };
    const flows = buildScenario(base, design, 2).document.demand.flows;
    expect(flows.map((flow) => flow.id)).toEqual(['eb', 'wb', 'eb-truck']);
  });

  it('demand for a type with no flow is reported, not invented', () => {
    const base = sample();
    base.demand.flows = base.demand.flows.filter((flow) => flow.vehicle_type !== 'bus');
    const design = designFromScenario(base, 2);
    design.demand = { ...design.demand, busesPerHour: 20 };
    const { document, notes } = buildScenario(base, design, 2);
    expect(document.demand.flows).toHaveLength(3);
    expect(notes[0]).toContain('No bus flow');
  });

  it('the whole cross-section is design data now, including the bike facility', () => {
    const base = sample();
    const design = designFromScenario(base, 2);
    expect(sameDesign(design, { ...design, crossSection: { ...design.crossSection, sidewalkWidthM: 4 } })).toBe(false);
    expect(sameDesign(design, { ...design, crossSection: { ...design.crossSection, medianType: 'raised', medianWidthM: 1.5 } })).toBe(false);
    expect(sameDesign(design, { ...design, crossSection: { ...design.crossSection, laneWidthM: 3.4 } })).toBe(false);
  });

  it('writes the bike facility, buffer, median, sidewalk and curb into the document', () => {
    const base = sample();
    const design = designFromScenario(base, 2);
    design.crossSection = {
      ...design.crossSection,
      bikeLane: true,
      bikeFacility: 'buffered',
      bikeBufferM: 0.6,
      medianType: 'raised',
      medianWidthM: 1.2,
      sidewalkWidthM: 1.8,
      curbPresent: true,
      curbHeightM: 0.2,
    };
    const { document } = buildScenario(base, design, 2);
    expect(document.road.edges[0].lanes[0]).toMatchObject({
      use: 'bicycle',
      width_m: 1.8,
      facility: 'buffered',
      buffer_width_m: 0.6,
    });
    expect(document.road.cross_section).toEqual({
      median: { type: 'raised', width_m: 1.2 },
      sidewalk: { left_present: true, left_width_m: 1.8, right_present: true, right_width_m: 1.8 },
      curb: { present: true, height_m: 0.2 },
    });
    // A painted lane carries no buffer, even after switching back from buffered.
    design.crossSection = { ...design.crossSection, bikeFacility: 'painted', sidewalkPresent: false, curbPresent: false };
    const painted = buildScenario(base, design, 3).document;
    expect(painted.road.edges[0].lanes[0].buffer_width_m).toBeUndefined();
    expect(painted.road.cross_section).toEqual({
      median: { type: 'raised', width_m: 1.2 },
      sidewalk: { left_present: false, right_present: false },
      curb: { present: false },
    });
    // Round trip: the built document expresses the design it was built from.
    expect(sameDesign(designFromScenario(painted, 2), design)).toBe(true);
  });
});

/** A real junction: four approaches, one wider and one with a bus lane. */
function junction(): ScenarioDocument {
  const doc = sample();
  const lane = (id: string, use = 'general', width_m = 3.5) => ({ id, use, direction: 'forward', width_m });
  doc.road.edges = [
    { id: 'in0', lanes: [lane('in0_0'), lane('in0_1')] },
    { id: 'in1', name: 'Main St', lanes: [lane('in1_0', 'bus', 3.3), lane('in1_1'), lane('in1_2')] },
    { id: 'in2', lanes: [lane('in2_0', 'general', 3.2), lane('in2_1', 'general', 3.2), lane('in2_2', 'general', 3.2)] },
    { id: 'in3', lanes: [lane('in3_0'), lane('in3_1')] },
  ];
  return doc;
}

describe('per-approach cross-sections', () => {
  const plain = PLAIN;

  it('takes the most common lane count as the default and keeps every other approach as it is', () => {
    const design = designFromScenario(junction(), 2);
    expect(design.crossSection).toEqual(plain);
    expect(design.approaches).toEqual({
      in1: { ...plain, busLane: true },
      in2: { ...plain, lanesPerDirection: 3, laneWidthM: 3.2 },
    });
    expect(designFromScenario(sample(), 2).approaches).toEqual({});
  });

  it('an unchanged junction copies its edges verbatim; an override rebuilds only its own edge', () => {
    const base = junction();
    expect(buildScenario(base, designFromScenario(base, 2), 2).document.road.edges).toEqual(base.road.edges);
    const design = designFromScenario(base, 2);
    design.approaches = { ...design.approaches, in3: { ...plain, lanesPerDirection: 1 } };
    const edges = buildScenario(base, design, 2).document.road.edges;
    expect(edges[3].lanes).toEqual([{ id: 'in3_0', use: 'general', direction: 'forward', width_m: 3.5 }]);
    expect(edges.slice(0, 3)).toEqual(base.road.edges.slice(0, 3));
    // A new default reaches edges without an override only.
    design.crossSection = { ...plain, bikeLane: true };
    const rebuilt = buildScenario(base, design, 3).document.road.edges;
    expect(rebuilt.map((edge) => edge.lanes.map((lane) => lane.use).join(','))).toEqual([
      'bicycle,general,general',
      'bus,general,general',
      'general,general,general',
      'general',
    ]);
    expect(sameDesign(designFromScenario(buildScenario(base, design, 3).document, 2), design)).toBe(true);
  });

  it('compares overrides, ignoring ones equal to the default', () => {
    const design = designFromScenario(junction(), 2);
    const toggledBack = { ...design, approaches: { ...design.approaches, in0: { ...plain, sidewalkWidthM: 4 } } };
    expect(sameDesign(design, toggledBack)).toBe(true);
    const edited = { ...design, approaches: { ...design.approaches, in1: { ...plain, busLane: false, laneWidthM: 3.3 } } };
    expect(sameDesign(design, edited)).toBe(false);
    expect(sameDesign(design, { ...design, approaches: {} })).toBe(false);
  });

  it('sets and drops one override; labels approaches by name or id', () => {
    const overrides = withApproach({}, plain, 'in0', { ...plain, busLane: true });
    expect(overrides).toEqual({ in0: { ...plain, busLane: true } });
    expect(withApproach(overrides, plain, 'in0', plain)).toEqual({});
    expect(withApproach(overrides, plain, 'in0', null)).toEqual({});
    const [first, second] = junction().road.edges;
    expect(approachLabel(first, 0)).toBe('Approach 1 (in0)');
    expect(approachLabel(second, 1)).toBe('Main St');
  });
});

describe('scenario files', () => {
  it('accepts the sample and rejects bad shapes with paths', () => {
    expect(parseScenarioDocument(sample()).id).toBe('ma-intersection');
    try {
      parseScenarioDocument({ ...sample(), schema_version: 2, road: { edges: [{}] } });
      throw new Error('expected a rejection');
    } catch (error) {
      expect(error).toBeInstanceOf(RunRequestError);
      expect((error as RunRequestError).issues.map((issue) => issue.path)).toEqual(['schema_version', 'road.edges[0].lanes']);
    }
  });
});

describe('bridge HTTP', () => {
  const json = (status: number, body: unknown) =>
    Promise.resolve(new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } }));

  it('derives the HTTP endpoints from the WebSocket URL', () => {
    expect(bridgeHttpUrl('ws://127.0.0.1:8765/ws', '/run')).toBe('http://127.0.0.1:8765/run');
    expect(bridgeHttpUrl('wss://lab.example/ws/', '/scenario')).toBe('https://lab.example/scenario');
  });

  it('posts the scenario to /run and returns the new run identity', async () => {
    const fetchImpl = vi.fn(() => json(200, { scenarioHash: 'h2', revision: 2, status: {} }));
    const accepted = await requestRun('ws://h:1/ws', { ...sample(), revision: 2 }, fetchImpl as unknown as typeof fetch);
    expect(accepted).toEqual({ scenarioHash: 'h2', revision: 2 });
    const [url, init] = fetchImpl.mock.calls[0] as unknown as [string, RequestInit];
    expect(url).toBe('http://h:1/run');
    expect(init.method).toBe('POST');
    expect(JSON.parse(init.body as string).scenario.revision).toBe(2);
  });

  it('surfaces rejected fields as path/message issues', async () => {
    const fetchImpl = () =>
      json(400, {
        error: {
          code: 'invalid_scenario',
          message: 'the scenario has 1 problem(s)',
          issues: [{ path: 'road.edges[0].lanes[0].width_m', message: 'must be a positive number' }],
        },
      });
    await expect(requestRun('ws://h:1/ws', sample(), fetchImpl as unknown as typeof fetch)).rejects.toMatchObject({
      code: 'invalid_scenario',
      issues: [{ path: 'road.edges[0].lanes[0].width_m', message: 'must be a positive number' }],
    });
  });

  it('reports an unreachable simulation instead of hanging', async () => {
    const fetchImpl = () => Promise.reject(new TypeError('Failed to fetch'));
    await expect(fetchActiveScenario('ws://h:1/ws', fetchImpl as unknown as typeof fetch)).rejects.toMatchObject({
      code: 'unreachable',
    });
  });

  it('reads the active scenario', async () => {
    const fetchImpl = () => json(200, { scenario: sample(), scenarioHash: 'h1' });
    const active = await fetchActiveScenario('ws://h:1/ws', fetchImpl as unknown as typeof fetch);
    expect(active.scenarioHash).toBe('h1');
    expect(active.scenario.revision).toBe(1);
  });
});

describe('run state machine', () => {
  const design = designFromScenario(sample(), 2);
  const requested: RunRecord = { revision: 2, design, scenarioHash: 'abc', requested: true };
  const idle = { state: 'idle' } as const;

  it('walks building -> starting -> running -> current', () => {
    expect(runPhase(false, idle, null, false, null)).toBe('no-scenario');
    expect(runPhase(true, { state: 'building' }, requested, false, STATUS)).toBe('building');
    // The status on screen still belongs to the previous run.
    expect(runPhase(true, idle, requested, false, { ...STATUS, scenarioHash: 'old' })).toBe('starting');
    expect(runPhase(true, idle, requested, false, { ...STATUS, state: 'loading' })).toBe('starting');
    expect(runPhase(true, idle, requested, false, STATUS)).toBe('running');
    expect(runPhase(true, idle, requested, false, { ...STATUS, state: 'finished', finished: true })).toBe('current');
  });

  it('an edit or an unrequested bridge run offers Run; failures offer Retry', () => {
    expect(runPhase(true, idle, requested, true, STATUS)).toBe('ready');
    expect(runPhase(true, idle, { ...requested, requested: false }, false, STATUS)).toBe('ready');
    expect(runPhase(true, idle, requested, false, { ...STATUS, state: 'error', error: 'sumo exited' })).toBe('failed');
    const failed = { state: 'failed', error: new RunRequestError('compile_failed', 'bad') } as const;
    expect(runPhase(true, failed, requested, false, STATUS)).toBe('failed');
  });

  it('labels the one primary button with the state', () => {
    expect(runProgress(STATUS)).toBe(0.25);
    expect(runButtonLabel('running', 0.349, false)).toBe('Running 34%');
    expect(runButtonLabel('ready', null, false)).toBe('Run experiment');
    expect(runButtonLabel('ready', null, true)).toBe('Run baseline');
    expect(runButtonLabel('current', 1, false)).toBe('Results current');
    expect(runButtonEnabled('current')).toBe(false);
    expect(runButtonEnabled('running')).toBe(false);
    expect(runButtonEnabled('failed')).toBe(true);
  });
});
