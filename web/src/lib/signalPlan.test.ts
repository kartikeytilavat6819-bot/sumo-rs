import { describe, expect, it } from 'vitest';
import { rbcFromPlan, scenarioPlans } from './signalPlan';

const phase = (name: string, duration_s: number, indication: string | null) => ({
  name,
  duration_s,
  movements: indication === null ? [] : [{ from_edge: 'a', to_edge: 'b', turn: 'straight', indication }],
});

// tools/sumo_bridge/samples/ma-intersection.json
const sample = {
  id: 'center-signal',
  node_id: 'center',
  offset_s: 0,
  phases: [phase('NS green', 30, 'green'), phase('NS yellow', 4, 'yellow'), phase('EW green', 30, 'green'), phase('EW yellow', 4, 'yellow')],
};

describe('scenarioPlans', () => {
  it('keeps well-formed plans and drops the rest', () => {
    expect(scenarioPlans({ plans: [sample, { id: 'x' }] })).toEqual([sample]);
    expect(scenarioPlans(undefined)).toEqual([]);
    expect(scenarioPlans([])).toEqual([]);
  });
});

describe('rbcFromPlan', () => {
  it('turns each green phase into a pretimed group with its yellow', () => {
    const setup = rbcFromPlan(sample);
    expect(setup?.dt).toBe(10);
    expect(setup?.phases).toEqual([1, 2].map((sg_id) => ({
      sg_id, ring: 0, barrier_group: 0, min_green: 300, passage: 0, max_green: 300, yellow: 40, red_clearance: 0, recall: true,
    })));
  });

  it('wraps leading clearance onto the last group and adds all-red phases', () => {
    const setup = rbcFromPlan({ ...sample, phases: [phase('all red', 2, null), phase('G', 10, 'green'), phase('R', 1.5, 'red')] });
    expect(setup?.phases).toHaveLength(1);
    expect(setup?.phases[0]).toMatchObject({ min_green: 100, yellow: 0, red_clearance: 35 });
  });

  it('is null without a green phase', () => {
    expect(rbcFromPlan({ ...sample, phases: [phase('Y', 3, 'yellow')] })).toBeNull();
  });
});
