export type ScenarioKind = 'baseline' | 'experiment';
export type MetricKey = 'delay' | 'throughput' | 'reliability' | 'queue';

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

export interface ScenarioMetrics {
  delay: number;
  throughput: number;
  reliability: number;
  queue: number;
}

export interface MetricPoint extends ScenarioMetrics {
  timeSeconds: number;
}

export interface ScenarioPreset {
  id: string;
  name: string;
  location: string;
  description: string;
  seed: number;
  durationSeconds: number;
  crossSection: CrossSection;
  demand: DemandSettings;
  metrics: ScenarioMetrics;
  series: MetricPoint[];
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
