export type ScenarioKind = 'baseline' | 'experiment';

/** Results metrics derived from the recorded bridge stream (`lib/results.ts`). */
export type MetricKey = 'queue' | 'delay' | 'throughput' | 'travelTime' | 'busDelay';

/** Bike facility class of a bicycle lane (MVP gap G1). */
export type BikeFacility = 'painted' | 'buffered' | 'separated';

/** Median kinds the cross-section model names; `none` is no median. */
export type MedianType = 'none' | 'painted' | 'raised';

export interface CrossSection {
  lanesPerDirection: number;
  laneWidthM: number;
  /** Sidewalk on both sides; the side controls are not split in the panel. */
  sidewalkPresent: boolean;
  sidewalkWidthM: number;
  busLane: boolean;
  bikeLane: boolean;
  /** Only meaningful when `bikeLane` is on. */
  bikeFacility: BikeFacility;
  /** Painted buffer beside the bike lane, metres; 0 when there is none. */
  bikeBufferM: number;
  medianType: MedianType;
  medianWidthM: number;
  curbPresent: boolean;
  curbHeightM: number;
}

export interface DemandSettings {
  passengerVehiclesPerHour: number;
  busesPerHour: number;
}

/** Turn movements one lane may make. */
export type LaneMovement = 'through' | 'left' | 'right' | 'left_through' | 'through_right' | 'all';

export interface ScenarioPreset {
  id: string;
  name: string;
  location: string;
  description: string;
  seed: number;
  crossSection: CrossSection;
  /** Per-approach cross-section overrides, keyed by edge id. */
  approaches?: Record<string, CrossSection>;
  /**
   * Per-lane movement of an approach edge, keyed by edge id: one entry per lane, index 0 =
   * rightmost lane (SUMO convention). Absent = netconvert infers connections (every lane
   * may make every movement). Compiled to `road.lane_movements` in the scenario document.
   */
  laneMovements?: Record<string, LaneMovement[]>;
  demand: DemandSettings;
}

/** Bridge/frame contract shared with tests/product. */
export interface VehiclePose {
  x: number;
  z: number;
  rotationY: number;
}

export type SignalColor = 'green' | 'amber' | 'red';

export interface SignalState {
  ns: SignalColor;
  ew: SignalColor;
  label: string;
}
