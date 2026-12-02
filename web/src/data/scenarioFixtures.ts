import type { ScenarioPreset } from '../types';

/**
 * Design presets for the cross-section and demand panels. They are NOT bridge
 * data and carry no metrics: every number the metrics panel shows is derived
 * from recorded bridge steps (`lib/results.ts`).
 */
export const baselineScenario: ScenarioPreset = {
  id: 'mass-ave-baseline',
  name: 'Massachusetts Ave × Broadway',
  location: 'Cambridge, MA · synthetic sample',
  description: 'Preserved baseline design.',
  seed: 42,
  crossSection: {
    lanesPerDirection: 2,
    laneWidthM: 3.5,
    sidewalkPresent: true,
    sidewalkWidthM: 2,
    busLane: false,
    bikeLane: false,
    bikeFacility: 'painted',
    bikeBufferM: 0,
    medianType: 'none',
    medianWidthM: 0,
    curbPresent: true,
    curbHeightM: 0.15,
  },
  demand: {
    passengerVehiclesPerHour: 900,
    busesPerHour: 20,
  },
};

export const experimentScenario: ScenarioPreset = {
  id: 'mass-ave-experiment',
  name: 'Massachusetts Ave × Broadway',
  location: 'Cambridge, MA · synthetic sample',
  description: 'Bus lane and bicycle facility experiment.',
  seed: 42,
  crossSection: {
    lanesPerDirection: 2,
    laneWidthM: 3.4,
    sidewalkPresent: true,
    sidewalkWidthM: 2.4,
    busLane: true,
    bikeLane: true,
    bikeFacility: 'buffered',
    bikeBufferM: 0.6,
    medianType: 'none',
    medianWidthM: 0,
    curbPresent: true,
    curbHeightM: 0.15,
  },
  demand: {
    passengerVehiclesPerHour: 1040,
    busesPerHour: 28,
  },
};

export function freshExperiment(): ScenarioPreset {
  return {
    ...experimentScenario,
    crossSection: { ...experimentScenario.crossSection },
    demand: { ...experimentScenario.demand },
  };
}
