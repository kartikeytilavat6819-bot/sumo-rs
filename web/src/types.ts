export type ScenarioKind = 'baseline' | 'experiment';

/** Results metrics derived from the recorded bridge stream (`lib/results.ts`). */
export type MetricKey = 'queue' | 'delay' | 'throughput' | 'travelTime' | 'busDelay';

export interface CrossSection {
  lanesPerDirection: number;
  laneWidthM: number;
  sidewalkWidthM: number;
  busLane: boolean;
  bikeLane: boolean;
}

export interface DemandSettings {
  passengerVehiclesPerHour: number;
  busesPerHour: number;
}

export interface ScenarioPreset {
  id: string;
  name: string;
  location: string;
  description: string;
  seed: number;
  crossSection: CrossSection;
  /** Per-approach cross-section overrides, keyed by edge id. */
  approaches?: Record<string, CrossSection>;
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
