import type { CrossSection } from '../types';

/** Facility widths used by the design panel and the derived total width. */
export const BUS_LANE_WIDTH_M = 3.3;
export const BIKE_LANE_WIDTH_M = 1.8;
/** Buffer the panel starts a buffered bike lane with, metres. */
export const BIKE_BUFFER_M = 0.6;
/** Curb height a new curb starts with, metres. */
export const CURB_HEIGHT_M = 0.15;

/** Buffer space a bicycle lane occupies: painted lanes have none. */
export function bikeBufferM(crossSection: CrossSection): number {
  return crossSection.bikeLane && crossSection.bikeFacility !== 'painted' ? crossSection.bikeBufferM : 0;
}

export function roadWidthM(crossSection: CrossSection): number {
  return (
    crossSection.lanesPerDirection * crossSection.laneWidthM * 2 +
    (crossSection.busLane ? BUS_LANE_WIDTH_M * 2 : 0) +
    (crossSection.bikeLane ? (BIKE_LANE_WIDTH_M + bikeBufferM(crossSection)) * 2 : 0) +
    (crossSection.medianType === 'none' ? 0 : crossSection.medianWidthM)
  );
}
