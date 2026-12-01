import type { CrossSection } from '../types';

/** Facility widths used by the design panel and the derived total width. */
export const BUS_LANE_WIDTH_M = 3.3;
export const BIKE_LANE_WIDTH_M = 1.8;

export function roadWidthM(crossSection: CrossSection): number {
  return (
    crossSection.lanesPerDirection * crossSection.laneWidthM * 2 +
    (crossSection.busLane ? BUS_LANE_WIDTH_M * 2 : 0) +
    (crossSection.bikeLane ? BIKE_LANE_WIDTH_M * 2 : 0)
  );
}
