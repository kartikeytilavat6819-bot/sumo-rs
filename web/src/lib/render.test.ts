/**
 * Performance-focused checks for the 3D renderer: draw-call budget, pooling,
 * allocation-free interpolation and adaptive quality. WebGL is not needed;
 * these exercise the Three.js scene graph and the pure per-frame code.
 */
import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import { SAMPLE_NET_XML } from '../data/sceneSample';
import { losEstimate, losFromDelay } from './los';
import { parseNetXml } from './netScene';
import { QUALITY_LEVELS, QualityGovernor } from './quality';
import { buildStaticScene, signalAspect, speedBand, VehicleLayer } from './sceneBuild';
import { buildStreetscape } from './streetscape';
import { frameAt, type Snapshot, type SnapshotVehicle } from './timeline';
import { PoseBuffer, queueSummary, vehicleKind, KIND_BIKE, KIND_BUS, KIND_CAR } from './vehiclePoses';

const network = parseNetXml(SAMPLE_NET_XML);

function vehicle(id: string, x: number, overrides: Partial<SnapshotVehicle> = {}): SnapshotVehicle {
  return { id, typeId: 'car', x, y: 0, angleDeg: 90, speedMps: 10, roadId: 'r', laneId: 'r_0', lanePositionM: x, ...overrides };
}

function snapshot(simTimeMs: number, vehicles: SnapshotVehicle[]): Snapshot {
  return { schemaVersion: 1, simTimeMs, vehicles, trafficLights: [{ id: 'c', phaseIndex: 0, phaseName: '', state: 'Gry' }] };
}

function drawCalls(root: THREE.Object3D): number {
  let calls = 0;
  root.traverse((object) => {
    if (object instanceof THREE.Mesh && object.visible) calls += 1;
  });
  return calls;
}

describe('draw-call budget', () => {
  it('renders the whole streetscape in a few dozen draw calls', () => {
    const statics = buildStaticScene(buildStreetscape(network), { x: 0, z: 0, size: 200 });
    // Ground + 5 surfaces + ~10 instanced kinds × (≤ 4 chunks for a 200 m net) + lamps.
    expect(drawCalls(statics.group)).toBeLessThanOrEqual(60);
    expect(new VehicleLayer().drawCalls).toBe(7);
  });

  it('chunks scenery so frustum culling still works', () => {
    const statics = buildStaticScene(buildStreetscape(network), { x: 0, z: 0, size: 200 });
    const trees = statics.group.children.filter((child) => child.name === 'trees') as THREE.InstancedMesh[];
    expect(trees.length).toBeGreaterThan(1);
    for (const mesh of trees) {
      expect(mesh.frustumCulled).toBe(true);
      expect(mesh.boundingSphere).not.toBeNull();
    }
  });
});

describe('vehicle pose interpolation', () => {
  const frames = [snapshot(0, [vehicle('a', 0), vehicle('b', 50)]), snapshot(1000, [vehicle('a', 10), vehicle('c', 5)])];

  it('matches frameAt for positions, speeds and arrivals', () => {
    const poses = new PoseBuffer(1);
    for (const time of [-5, 0, 250, 500, 999, 1000, 4000]) {
      poses.write(frames, time);
      const expected = frameAt(frames, time)!;
      expect(poses.count).toBe(expected.vehicles.length);
      expected.vehicles.forEach((entry, index) => {
        expect(poses.ids[index]).toBe(entry.id);
        expect(poses.x[index]).toBeCloseTo(entry.x, 4);
        expect(poses.angleDeg[index]).toBeCloseTo(entry.angleDeg, 4);
      });
    }
  });

  it('reuses its buffers between frames', () => {
    const poses = new PoseBuffer(8);
    poses.write(frames, 100);
    const arrays = [poses.x, poses.y, poses.angleDeg, poses.speedMps, poses.kind];
    for (let time = 0; time < 1000; time += 16) poses.write(frames, time);
    expect([poses.x, poses.y, poses.angleDeg, poses.speedMps, poses.kind]).toEqual(arrays);
    expect(poses.x).toBe(arrays[0]);
  });

  it('keeps 2 000 vehicles under a frame budget', () => {
    const many = (time: number, offset: number) =>
      snapshot(time, Array.from({ length: 2000 }, (_, index) => vehicle(`v${index}`, index * 6 + offset, { speedMps: index % 3 })));
    const recording = [many(0, 0), many(100, 1), many(200, 2)];
    const poses = new PoseBuffer();
    const layer = new VehicleLayer();
    const limits = new Map<string, number>();
    poses.write(recording, 50);
    layer.update(poses, { speed: true, queues: true }, limits);
    const started = performance.now();
    for (let frame = 0; frame < 120; frame += 1) {
      poses.write(recording, (frame * 1.6) % 200);
      layer.update(poses, { speed: true, queues: true }, limits);
    }
    const perFrameMs = (performance.now() - started) / 120;
    // Generous for CI; on a desktop this is well under 1 ms.
    expect(perFrameMs).toBeLessThan(8);
  });

  it('classifies silhouettes from type ids', () => {
    expect(vehicleKind('passenger')).toBe(KIND_CAR);
    expect(vehicleKind('city_bus')).toBe(KIND_BUS);
    expect(vehicleKind('bicycle')).toBe(KIND_BIKE);
  });

  it('summarises the longest queue per snapshot', () => {
    const queued = snapshot(0, [
      vehicle('a', 0, { speedMps: 0, roadId: 'north_in' }),
      vehicle('b', 5, { speedMps: 0.05, roadId: 'north_in' }),
      vehicle('c', 9, { speedMps: 0, roadId: 'east_in' }),
      vehicle('d', 20, { speedMps: 8, roadId: 'east_in' }),
    ]);
    expect(queueSummary(queued)).toEqual({ halted: 3, worstRoadId: 'north_in', worstHalted: 2 });
    expect(queueSummary(snapshot(0, [vehicle('a', 0)]))).toEqual({ halted: 0, worstRoadId: null, worstHalted: 0 });
  });
});

describe('overlays', () => {
  it('maps SUMO signal characters to lamp aspects', () => {
    expect(['G', 'g', 'y', 'u', 'r', 's', 'o', undefined].map(signalAspect)).toEqual([
      'green',
      'green',
      'amber',
      'amber',
      'red',
      'red',
      'dark',
      'dark',
    ]);
  });

  it('bands speed against the lane limit', () => {
    expect(speedBand(0.05, 13.9)).toBe('stopped');
    expect(speedBand(5, 13.9)).toBe('slow');
    expect(speedBand(12, 13.9)).toBe('flowing');
  });
});

describe('level of service estimate', () => {
  it('uses the HCM signalized delay thresholds', () => {
    expect([0, 10, 10.1, 20, 35, 55, 80, 80.1].map(losFromDelay)).toEqual(['A', 'A', 'B', 'B', 'C', 'D', 'E', 'F']);
  });

  it('refuses to grade without a delay sample', () => {
    expect(losEstimate(null, 0)).toBeNull();
    expect(losEstimate(12, 0)).toBeNull();
    expect(losEstimate(12, 4)).toBe('B');
  });
});

describe('adaptive quality', () => {
  it('ignores warm-up hitches and steps down under sustained slow frames', () => {
    const governor = new QualityGovernor();
    for (let frame = 0; frame < 60; frame += 1) governor.sample(40);
    expect(governor.level).toBe(0);
    let changes = 0;
    for (let frame = 0; frame < 400; frame += 1) if (governor.sample(30)) changes += 1;
    expect(changes).toBeGreaterThan(0);
    expect(governor.level).toBe(Math.min(changes, QUALITY_LEVELS.length - 1));
  });

  it('stays put at 60 fps and ignores stalls', () => {
    const governor = new QualityGovernor();
    for (let frame = 0; frame < 2000; frame += 1) governor.sample(frame % 100 === 0 ? 5000 : 16.7);
    expect(governor.level).toBe(0);
  });

  it('climbs back after a long run of fast frames', () => {
    const governor = new QualityGovernor(2);
    for (let frame = 0; frame < 2000; frame += 1) governor.sample(6);
    expect(governor.level).toBeLessThan(2);
  });

  it('never exceeds the pixel-ratio cap of the current level', () => {
    expect(QUALITY_LEVELS.map((level) => level.maxPixelRatio)).toEqual([2, 1.5, 1, 0.75]);
    expect(QUALITY_LEVELS.filter((level) => level.shadows).length).toBe(2);
  });
});
