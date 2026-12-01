import type { ScenarioPreset } from '../types';

/**
 * Illustrative scenario presets for the design panels and the metrics chart.
 * They are NOT bridge data: the 3D viewport and playback read the WebSocket
 * snapshot stream instead. No results document exists in the P11 contract yet.
 */
export const baselineScenario: ScenarioPreset = {
  id: 'mass-ave-baseline',
  name: 'Massachusetts Ave × Broadway',
  location: 'Cambridge, MA · synthetic sample',
  description: 'Preserved baseline for the browser scaffold.',
  seed: 42,
  durationSeconds: 900,
  crossSection: {
    lanesPerDirection: 2,
    laneWidthM: 3.5,
    sidewalkWidthM: 2,
    busLane: false,
    bikeLane: false,
  },
  demand: {
    passengerVehiclesPerHour: 900,
    busesPerHour: 20,
  },
  metrics: {
    delay: 31.6,
    throughput: 812,
    reliability: 0.72,
    queue: 18.4,
  },
  series: [
    { timeSeconds: 0, delay: 24.1, throughput: 736, reliability: 0.79, queue: 12.2 },
    { timeSeconds: 150, delay: 28.7, throughput: 771, reliability: 0.77, queue: 14.8 },
    { timeSeconds: 300, delay: 34.2, throughput: 798, reliability: 0.74, queue: 17.1 },
    { timeSeconds: 450, delay: 38.5, throughput: 824, reliability: 0.71, queue: 19.6 },
    { timeSeconds: 600, delay: 33.8, throughput: 846, reliability: 0.73, queue: 18.9 },
    { timeSeconds: 750, delay: 29.4, throughput: 829, reliability: 0.76, queue: 16.4 },
    { timeSeconds: 900, delay: 31.6, throughput: 812, reliability: 0.72, queue: 18.4 },
  ],
};

export const experimentScenario: ScenarioPreset = {
  id: 'mass-ave-experiment',
  name: 'Massachusetts Ave × Broadway',
  location: 'Cambridge, MA · synthetic sample',
  description: 'Illustrative bus priority and bicycle facility experiment.',
  seed: 42,
  durationSeconds: 900,
  crossSection: {
    lanesPerDirection: 2,
    laneWidthM: 3.4,
    sidewalkWidthM: 2.4,
    busLane: true,
    bikeLane: true,
  },
  demand: {
    passengerVehiclesPerHour: 1040,
    busesPerHour: 28,
  },
  metrics: {
    delay: 22.4,
    throughput: 947,
    reliability: 0.86,
    queue: 12.1,
  },
  series: [
    { timeSeconds: 0, delay: 20.3, throughput: 884, reliability: 0.9, queue: 9.4 },
    { timeSeconds: 150, delay: 21.8, throughput: 921, reliability: 0.89, queue: 10.2 },
    { timeSeconds: 300, delay: 23.6, throughput: 953, reliability: 0.87, queue: 11.7 },
    { timeSeconds: 450, delay: 25.1, throughput: 971, reliability: 0.85, queue: 13.2 },
    { timeSeconds: 600, delay: 22.9, throughput: 958, reliability: 0.87, queue: 12.4 },
    { timeSeconds: 750, delay: 21.2, throughput: 936, reliability: 0.89, queue: 10.8 },
    { timeSeconds: 900, delay: 22.4, throughput: 947, reliability: 0.86, queue: 12.1 },
  ],
};

export function freshExperiment(): ScenarioPreset {
  return {
    ...experimentScenario,
    crossSection: { ...experimentScenario.crossSection },
    demand: { ...experimentScenario.demand },
  };
}
