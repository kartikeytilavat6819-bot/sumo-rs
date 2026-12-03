import type { CrossSection, LaneMovement } from '../types';

/** Every movement a lane may make, in the order a click cycles through them. */
export const LANE_MOVEMENTS: readonly LaneMovement[] = ['through', 'right', 'left', 'through_right', 'left_through', 'all'];

/** What a lane shows before its approach has stored movements. */
export const DEFAULT_LANE_MOVEMENT: LaneMovement = 'through';

/** Short label shown on a lane cell. */
export const LANE_MOVEMENT_LABELS: Record<LaneMovement, string> = {
  through: 'T',
  left: 'L',
  right: 'R',
  left_through: 'L+T',
  through_right: 'T+R',
  all: 'All',
};

/** Spoken name of a movement, for aria-labels. */
export const LANE_MOVEMENT_NAMES: Record<LaneMovement, string> = {
  through: 'through',
  left: 'left',
  right: 'right',
  left_through: 'left and through',
  through_right: 'through and right',
  all: 'all movements',
};

export type LaneUse = 'bicycle' | 'bus' | 'general';

/**
 * Lane uses of an approach, index 0 = rightmost lane. Same order as `designLanes` in
 * lib/runLoop.ts (bicycle, bus, then general lanes): the backend wants one movement per lane.
 */
export function laneUses(section: CrossSection): LaneUse[] {
  return [
    ...(section.bikeLane ? (['bicycle'] as const) : []),
    ...(section.busLane ? (['bus'] as const) : []),
    ...Array.from({ length: section.lanesPerDirection }, (): LaneUse => 'general'),
  ];
}

/** The movement after `movement` in the click cycle. */
export function nextLaneMovement(movement: LaneMovement): LaneMovement {
  const index = LANE_MOVEMENTS.indexOf(movement);
  return LANE_MOVEMENTS[(index + 1) % LANE_MOVEMENTS.length] ?? DEFAULT_LANE_MOVEMENT;
}

/**
 * One movement per lane of `section`, whatever is stored: missing lanes get the default and
 * lanes beyond the current lane count are dropped.
 */
export function normalizeLaneMovements(section: CrossSection, stored?: readonly LaneMovement[]): LaneMovement[] {
  return laneUses(section).map((_, index) => stored?.[index] ?? DEFAULT_LANE_MOVEMENT);
}

/** `movements` with lane `laneIndex` of `edgeId` moved one step along the cycle. */
export function cycleLaneMovement(
  movements: Record<string, LaneMovement[]>,
  edgeId: string,
  section: CrossSection,
  laneIndex: number,
): Record<string, LaneMovement[]> {
  const lanes = normalizeLaneMovements(section, movements[edgeId]);
  const current = lanes[laneIndex];
  if (current === undefined) return movements;
  lanes[laneIndex] = nextLaneMovement(current);
  return { ...movements, [edgeId]: lanes };
}
