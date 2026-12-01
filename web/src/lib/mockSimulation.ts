import type {
  CrossSection,
  DemandSettings,
  MetricKey,
  MetricPoint,
  MockVehicle,
  ScenarioPreset,
  SignalState,
  VehiclePose,
} from '../types';

export const ROAD_LENGTH_M = 150;
export const BUS_LANE_WIDTH_M = 3.3;
export const BIKE_LANE_WIDTH_M = 1.8;

export function roadWidthM(crossSection: CrossSection): number {
  return (
    crossSection.lanesPerDirection * crossSection.laneWidthM * 2 +
    (crossSection.busLane ? BUS_LANE_WIDTH_M * 2 : 0) +
    (crossSection.bikeLane ? BIKE_LANE_WIDTH_M * 2 : 0)
  );
}

export function signalAt(timeSeconds: number): SignalState {
  const phase = ((timeSeconds % 32) + 32) % 32;
  if (phase < 12) return { ns: 'green', ew: 'red', label: 'North–south green' };
  if (phase < 15) return { ns: 'amber', ew: 'red', label: 'North–south amber' };
  if (phase < 17) return { ns: 'red', ew: 'red', label: 'All-red clearance' };
  if (phase < 29) return { ns: 'red', ew: 'green', label: 'East–west green' };
  if (phase < 32) return { ns: 'red', ew: 'amber', label: 'East–west amber' };
  return { ns: 'red', ew: 'red', label: 'All-red clearance' };
}

const CAR_COLORS = ['#e9b44c', '#55b8c9', '#ef7d63', '#a8c686', '#d7d9e0', '#7f9cf5'];

export function createMockVehicles(
  crossSection: CrossSection,
  demand: DemandSettings,
  seed: number,
): MockVehicle[] {
  const vehicles: MockVehicle[] = [];
  const carCount = Math.max(6, Math.round(demand.passengerVehiclesPerHour / 90));
  const busCount = demand.busesPerHour === 0 ? 0 : Math.max(1, Math.round(demand.busesPerHour / 7));

  for (let index = 0; index < carCount; index += 1) {
    const axis = index % 2 === 0 ? 'ew' : 'ns';
    vehicles.push({
      id: `car-${index}`,
      axis,
      direction: index % 4 < 2 ? 1 : -1,
      lane: index % crossSection.lanesPerDirection,
      kind: 'car',
      color: CAR_COLORS[(index + seed) % CAR_COLORS.length],
      startM: -ROAD_LENGTH_M / 2 + ((index * 29 + seed * 7) % ROAD_LENGTH_M),
      speedMps: 8 + (index % 4),
    });
  }

  for (let index = 0; index < busCount; index += 1) {
    vehicles.push({
      id: `bus-${index}`,
      axis: index % 2 === 0 ? 'ew' : 'ns',
      direction: index % 4 < 2 ? 1 : -1,
      lane: crossSection.lanesPerDirection,
      kind: 'bus',
      color: '#f2c14e',
      startM: -ROAD_LENGTH_M / 2 + ((index * 41 + seed * 11) % ROAD_LENGTH_M),
      speedMps: 7,
    });
  }

  if (crossSection.bikeLane) {
    for (let index = 0; index < 4; index += 1) {
      vehicles.push({
        id: `bike-${index}`,
        axis: index % 2 === 0 ? 'ew' : 'ns',
        direction: index % 4 < 2 ? 1 : -1,
        lane: crossSection.lanesPerDirection + (crossSection.busLane ? 1 : 0),
        kind: 'bike',
        color: '#58d68d',
        startM: -ROAD_LENGTH_M / 2 + ((index * 37 + seed * 13) % ROAD_LENGTH_M),
        speedMps: 4.5,
      });
    }
  }

  return vehicles;
}

function laneOffsetM(crossSection: CrossSection, vehicle: MockVehicle): number {
  const generalLanesWidth = crossSection.lanesPerDirection * crossSection.laneWidthM;
  if (vehicle.kind === 'bike') {
    return generalLanesWidth + (crossSection.busLane ? BUS_LANE_WIDTH_M : 0) + BIKE_LANE_WIDTH_M / 2;
  }
  if (vehicle.kind === 'bus' && crossSection.busLane) {
    return generalLanesWidth + BUS_LANE_WIDTH_M / 2;
  }
  return vehicle.lane * crossSection.laneWidthM + crossSection.laneWidthM / 2;
}

export function vehiclePose(
  vehicle: MockVehicle,
  crossSection: CrossSection,
  timeSeconds: number,
): VehiclePose {
  const travel = vehicle.startM + vehicle.speedMps * timeSeconds * vehicle.direction;
  const along = ((travel + ROAD_LENGTH_M / 2) % ROAD_LENGTH_M + ROAD_LENGTH_M) % ROAD_LENGTH_M - ROAD_LENGTH_M / 2;
  const lateral = laneOffsetM(crossSection, vehicle) * vehicle.direction;
  if (vehicle.axis === 'ew') {
    return { x: along, z: lateral, rotationY: vehicle.direction === 1 ? 0 : Math.PI };
  }
  return { x: -lateral, z: along, rotationY: vehicle.direction === 1 ? -Math.PI / 2 : Math.PI / 2 };
}

export function metricAt(scenario: ScenarioPreset, metric: MetricKey, timeSeconds: number): number {
  const series = scenario.series;
  const boundedTime = Math.max(0, Math.min(timeSeconds, scenario.durationSeconds));
  for (let index = 1; index < series.length; index += 1) {
    const right = series[index];
    const left = series[index - 1];
    if (boundedTime <= right.timeSeconds) {
      const span = right.timeSeconds - left.timeSeconds;
      const fraction = span === 0 ? 0 : (boundedTime - left.timeSeconds) / span;
      return left[metric] + (right[metric] - left[metric]) * fraction;
    }
  }
  return series[series.length - 1][metric];
}

export function metricDomain(series: MetricPoint[][], metric: MetricKey) {
  const values = series.flatMap((points) => points.map((point) => point[metric]));
  const minimum = Math.min(...values);
  const maximum = Math.max(...values);
  const padding = Math.max((maximum - minimum) * 0.15, metric === 'reliability' ? 0.02 : 1);
  return { low: minimum - padding, high: maximum + padding };
}

export function chartPoints(
  series: MetricPoint[],
  metric: MetricKey,
  width: number,
  height: number,
  domain = metricDomain([series], metric),
) {
  const lastTime = series[series.length - 1].timeSeconds;
  return series.map((point) => ({
    x: (point.timeSeconds / lastTime) * width,
    y: height - ((point[metric] - domain.low) / (domain.high - domain.low)) * height,
  }));
}
