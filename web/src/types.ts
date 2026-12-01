export type ScenarioKind = 'baseline' | 'experiment';
export type MetricKey = 'delay' | 'throughput' | 'reliability' | 'queue';
export type SignalColor = 'green' | 'amber' | 'red';
export type RoadAxis = 'ew' | 'ns';
export type VehicleKind = 'car' | 'bus' | 'bike';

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

export interface MockVehicle {
  id: string;
  axis: RoadAxis;
  direction: 1 | -1;
  lane: number;
  kind: VehicleKind;
  color: string;
  startM: number;
  speedMps: number;
}

export interface VehiclePose {
  x: number;
  z: number;
  rotationY: number;
}

export interface SignalState {
  ns: SignalColor;
  ew: SignalColor;
  label: string;
}
