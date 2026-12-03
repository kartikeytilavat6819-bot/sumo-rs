/**
 * The scenario's fixed-time signal plans (`signals.plans`, crates/scenario SignalPlan) as an
 * RBC phase list for the Engines tab. The scenario carries no VAP/PUA source, so only RBC has a
 * scenario-driven setup.
 */
import type { PhaseConfig, RbcSetup } from '../components/EnginePanel';

export interface PlanPhase {
  name: string;
  duration_s: number;
  movements: { indication: string }[];
}
export interface SignalPlanDoc {
  id: string;
  node_id: string;
  phases: PlanPhase[];
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

function isPlan(value: unknown): value is SignalPlanDoc {
  return (
    isRecord(value) &&
    typeof value.id === 'string' &&
    typeof value.node_id === 'string' &&
    Array.isArray(value.phases) &&
    value.phases.every(
      (phase) =>
        isRecord(phase) &&
        typeof phase.duration_s === 'number' &&
        Number.isFinite(phase.duration_s) &&
        phase.duration_s >= 0 &&
        Array.isArray(phase.movements) &&
        phase.movements.every((movement) => isRecord(movement) && typeof movement.indication === 'string'),
    )
  );
}

/** Well-formed plans of a scenario's `signals` value; anything else is dropped, never thrown. */
export function scenarioPlans(signals: unknown): SignalPlanDoc[] {
  return isRecord(signals) && Array.isArray(signals.plans) ? signals.plans.filter(isPlan) : [];
}

/**
 * A pretimed plan as one RBC ring: every phase that shows green becomes a signal group (sg_id in
 * plan order) with min = max green = its duration and recall on; the yellow and all-red phases
 * after it become its yellow and red clearance. Times in tenths of a second. Plan `offset_s` is
 * not applied: the engine always starts at t = 0. Null when the plan has no green phase.
 */
export function rbcFromPlan(plan: SignalPlanDoc): RbcSetup | null {
  const phases: PhaseConfig[] = [];
  const lead = { yellow: 0, red: 0 }; // clearance before the first green wraps onto the last group
  for (const phase of plan.phases) {
    const shows = (indication: string) => phase.movements.some((movement) => movement.indication === indication);
    const tenths = Math.round(phase.duration_s * 10);
    const target = phases.at(-1) ?? null;
    if (shows('green')) {
      phases.push({
        sg_id: phases.length + 1,
        ring: 0,
        barrier_group: 0,
        min_green: tenths,
        passage: 0,
        max_green: tenths,
        yellow: 0,
        red_clearance: 0,
        recall: true,
      });
    } else if (shows('yellow')) {
      if (target) target.yellow += tenths;
      else lead.yellow += tenths;
    } else if (target) {
      target.red_clearance += tenths;
    } else {
      lead.red += tenths;
    }
  }
  const last = phases.at(-1);
  if (!last) return null;
  last.yellow += lead.yellow;
  last.red_clearance += lead.red;
  return { phases, dt: 10, label: `plan ${plan.id} (node ${plan.node_id})` };
}
