/**
 * Three.js objects for the live scene: one merged mesh per surface kind,
 * chunked InstancedMeshes for scenery (so frustum culling still works), and
 * pooled InstancedMeshes for vehicles, queue markers and signal lamps.
 *
 * Shared geometries and materials only; nothing here runs per frame except
 * `VehicleLayer.update` and `SignalLayer.update`, which allocate nothing.
 */
import * as THREE from 'three';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';
import { HALT_SPEED_MPS } from './results';
import type { Snapshot } from './timeline';
import { hashString, type Placement, type SignalHead, type StreetscapeLayout, type TriangleSoup } from './streetscape';
import { KIND_BIKE, KIND_BUS, type PoseBuffer } from './vehiclePoses';

/** Scenery chunk edge (m); one draw call per kind per non-empty chunk. */
export const CHUNK_M = 250;

/* Geometry helpers ------------------------------------------------------- */

function painted(geometry: THREE.BufferGeometry, color: THREE.ColorRepresentation, x = 0, y = 0, z = 0) {
  const flat = geometry.index ? geometry.toNonIndexed() : geometry;
  if (flat !== geometry) geometry.dispose();
  flat.deleteAttribute('uv');
  flat.translate(x, y, z);
  const tint = new THREE.Color(color);
  const count = flat.getAttribute('position').count;
  const colors = new Float32Array(count * 3);
  for (let index = 0; index < count; index += 1) tint.toArray(colors, index * 3);
  flat.setAttribute('color', new THREE.BufferAttribute(colors, 3));
  return flat;
}

function merged(parts: THREE.BufferGeometry[]): THREE.BufferGeometry {
  const geometry = mergeGeometries(parts);
  parts.forEach((part) => part.dispose());
  if (!geometry) throw new Error('Could not merge scene geometry');
  geometry.computeBoundingSphere();
  return geometry;
}

const box = (w: number, h: number, d: number) => new THREE.BoxGeometry(w, h, d);
const cylinder = (r: number, h: number, segments = 8) => new THREE.CylinderGeometry(r, r, h, segments);
const wheel = (r: number, w: number) => new THREE.CylinderGeometry(r, r, w, 10).rotateX(Math.PI / 2);

/** Soup → BufferGeometry with world-space UVs (metres / 4) for the noise textures. */
export function soupGeometry(soup: TriangleSoup): THREE.BufferGeometry {
  const geometry = new THREE.BufferGeometry();
  const positions = new Float32Array(soup.positions);
  const uvs = new Float32Array((positions.length / 3) * 2);
  for (let index = 0, uv = 0; index < positions.length; index += 3, uv += 2) {
    uvs[uv] = positions[index] / 4;
    uvs[uv + 1] = positions[index + 2] / 4;
  }
  geometry.setAttribute('position', new THREE.BufferAttribute(positions, 3));
  geometry.setAttribute('color', new THREE.BufferAttribute(new Float32Array(soup.colors), 3));
  geometry.setAttribute('uv', new THREE.BufferAttribute(uvs, 2));
  geometry.computeVertexNormals();
  geometry.computeBoundingSphere();
  return geometry;
}

/** Tileable value noise around 1.0, used as albedo/roughness grain. */
export function noiseTexture(size = 64, amplitude = 0.16, seed = 7): THREE.DataTexture {
  const data = new Uint8Array(size * size * 4);
  let state = seed;
  const random = () => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return state / 4294967296;
  };
  for (let index = 0; index < size * size; index += 1) {
    const value = Math.round(255 * (1 - amplitude + random() * amplitude));
    data.set([value, value, value, 255], index * 4);
  }
  const texture = new THREE.DataTexture(data, size, size);
  texture.wrapS = THREE.RepeatWrapping;
  texture.wrapT = THREE.RepeatWrapping;
  texture.magFilter = THREE.LinearFilter;
  texture.minFilter = THREE.LinearMipmapLinearFilter;
  texture.generateMipmaps = true;
  texture.needsUpdate = true;
  return texture;
}

/* Scenery prototypes (origin on the ground, +x = along the street) ------- */

export function treeGeometry(): THREE.BufferGeometry {
  return merged([
    painted(cylinder(0.14, 2.8, 6), '#5b4632', 0, 1.4, 0),
    painted(new THREE.IcosahedronGeometry(1.9, 0), '#4f7a3a', 0, 3.9, 0),
    painted(new THREE.IcosahedronGeometry(1.3, 0), '#5d8a44', 0.4, 5, 0.3),
  ]);
}

export function shrubGeometry(): THREE.BufferGeometry {
  return merged([painted(new THREE.IcosahedronGeometry(0.7, 0).scale(1, 0.7, 1), '#456b34', 0, 0.45, 0)]);
}

/** Streetlight; the arm reaches towards local -z (the carriageway). */
export function lightGeometry(): THREE.BufferGeometry {
  return merged([
    painted(cylinder(0.08, 7.5, 6), '#4a4f55', 0, 3.75, 0),
    painted(box(0.08, 0.08, 1.8), '#4a4f55', 0, 7.45, -0.9),
    painted(box(0.5, 0.12, 0.28), '#fff3c4', 0, 7.38, -1.75),
  ]);
}

/** Bus shelter: roof, back glazing on +z, posts and a bench. */
export function shelterGeometry(): THREE.BufferGeometry {
  return merged([
    painted(box(3.8, 0.1, 1.7), '#3e4a52', 0, 2.55, 0),
    painted(box(3.6, 2.1, 0.05), '#a9c4cf', 0, 1.3, 0.75),
    painted(box(0.08, 2.5, 0.08), '#3e4a52', -1.8, 1.25, 0.75),
    painted(box(0.08, 2.5, 0.08), '#3e4a52', 1.8, 1.25, 0.75),
    painted(box(0.05, 2.1, 1.4), '#a9c4cf', -1.85, 1.3, 0.1),
    painted(box(2.2, 0.08, 0.4), '#7a6a58', 0, 0.48, 0.45),
  ]);
}

/** Curb ramp with a yellow tactile pad at the street edge (-z). */
export function rampGeometry(): THREE.BufferGeometry {
  return merged([
    painted(box(1, 0.1, 1), '#c7c4bd', 0, 0.05, 0),
    painted(box(0.9, 0.02, 0.35), '#d9b43b', 0, 0.11, -0.3),
  ]);
}

/** Unit building: body, darker shopfront band and roof cap. Scaled per instance. */
export function buildingGeometry(): THREE.BufferGeometry {
  return merged([
    painted(box(1, 1, 1), '#ffffff', 0, 0.5, 0),
    painted(box(1.004, 0.1, 1.004), '#4a5560', 0, 0.05, 0),
    painted(box(1.02, 0.015, 1.02), '#8a8d8f', 0, 1.0, 0),
  ]);
}

const BUILDING_TINTS = ['#c9b9a3', '#b8a58f', '#d7d0c4', '#a6765e', '#9aa3a8', '#cfc2ad', '#b4846a', '#e2ddd3'].map(
  (hex) => new THREE.Color(hex),
);

/* Instancing ------------------------------------------------------------- */

const scratchMatrix = new THREE.Matrix4();
const scratchPosition = new THREE.Vector3();
const scratchQuaternion = new THREE.Quaternion();
const scratchScale = new THREE.Vector3();
const scratchColor = new THREE.Color();
const UP = new THREE.Vector3(0, 1, 0);

function composeInto(target: THREE.Matrix4, x: number, y: number, z: number, yaw: number, sx = 1, sy = 1, sz = 1) {
  scratchPosition.set(x, y, z);
  scratchQuaternion.setFromAxisAngle(UP, yaw);
  scratchScale.set(sx, sy, sz);
  return target.compose(scratchPosition, scratchQuaternion, scratchScale);
}

/** Chunked instanced meshes for a list of placements. */
export function instancedChunks(
  name: string,
  geometry: THREE.BufferGeometry,
  material: THREE.Material,
  placements: Placement[],
  options: { castShadow?: boolean; chunked?: boolean; tint?: (placement: Placement, target: THREE.Color) => void } = {},
): THREE.InstancedMesh[] {
  const chunks = new Map<string, Placement[]>();
  for (const placement of placements) {
    // Sparse kinds (signals, shelters, ramps) stay one mesh: a draw call each beats culling them.
    const key = options.chunked ? `${Math.floor(placement.x / CHUNK_M)},${Math.floor(placement.z / CHUNK_M)}` : '';
    const list = chunks.get(key);
    if (list) list.push(placement);
    else chunks.set(key, [placement]);
  }
  const meshes: THREE.InstancedMesh[] = [];
  for (const list of chunks.values()) {
    const mesh = new THREE.InstancedMesh(geometry, material, list.length);
    mesh.name = name;
    list.forEach((placement, index) => {
      mesh.setMatrixAt(
        index,
        composeInto(scratchMatrix, placement.x, placement.y, placement.z, placement.rotationY, placement.sx, placement.sy, placement.sz),
      );
      if (options.tint) {
        options.tint(placement, scratchColor);
        mesh.setColorAt(index, scratchColor);
      }
    });
    mesh.castShadow = options.castShadow ?? false;
    mesh.receiveShadow = true;
    mesh.instanceMatrix.needsUpdate = true;
    // Bounds over all instances, so the chunk is culled as one unit.
    mesh.computeBoundingSphere();
    meshes.push(mesh);
  }
  return meshes;
}

/* Static scene ---------------------------------------------------------- */

export interface StaticScene {
  group: THREE.Group;
  /** Objects hidden at the lowest quality level. */
  detail: THREE.Object3D[];
  signals: SignalLayer;
  textures: THREE.Texture[];
}

export function buildStaticScene(layout: StreetscapeLayout, extent: { x: number; z: number; size: number }): StaticScene {
  const group = new THREE.Group();
  group.name = 'streetscape';
  const grain = noiseTexture(64, 0.18, 7);
  const fineGrain = noiseTexture(32, 0.1, 11);
  grain.repeat.set(1, 1);

  const ground = new THREE.Mesh(
    new THREE.PlaneGeometry(extent.size * 3, extent.size * 3).rotateX(-Math.PI / 2),
    new THREE.MeshStandardMaterial({ color: '#7f9566', roughness: 1, map: grain }),
  );
  ground.name = 'ground';
  ground.position.set(extent.x, 0, extent.z);
  ground.receiveShadow = true;
  group.add(ground);

  const surface = (name: string, soup: TriangleSoup, material: THREE.Material) => {
    if (soup.positions.length === 0) return;
    const mesh = new THREE.Mesh(soupGeometry(soup), material);
    mesh.name = name;
    mesh.receiveShadow = true;
    group.add(mesh);
  };
  surface('road', layout.road, new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.92, roughnessMap: grain, map: fineGrain }));
  surface(
    'markings',
    layout.markings,
    new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.7, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2 }),
  );
  surface('curbs', layout.curbs, new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.85 }));
  surface('sidewalks', layout.sidewalks, new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.9, map: grain }));
  surface('planting', layout.planting, new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 1, map: grain }));

  const lit = (roughness: number) => new THREE.MeshStandardMaterial({ vertexColors: true, roughness });
  const add = (meshes: THREE.InstancedMesh[]) => {
    meshes.forEach((mesh) => group.add(mesh));
    return meshes;
  };
  const vary = (amount: number) => (placement: Placement, target: THREE.Color) => {
    const shade = 1 - amount / 2 + placement.variant * amount;
    target.setRGB(shade, shade, shade);
  };
  add(instancedChunks('trees', treeGeometry(), lit(0.95), layout.trees, { castShadow: true, chunked: true, tint: vary(0.3) }));
  const shrubs = add(instancedChunks('shrubs', shrubGeometry(), lit(1), layout.shrubs, { chunked: true, tint: vary(0.35) }));
  add(instancedChunks('lights', lightGeometry(), lit(0.5), layout.lights, { chunked: true }));
  add(instancedChunks('shelters', shelterGeometry(), lit(0.4), layout.shelters, { castShadow: true }));
  const ramps = add(instancedChunks('ramps', rampGeometry(), lit(0.9), layout.ramps));
  add(
    instancedChunks('buildings', buildingGeometry(), lit(0.85), layout.buildings, {
      castShadow: true,
      chunked: true,
      tint: (placement, target) => target.copy(BUILDING_TINTS[Math.floor(placement.variant * BUILDING_TINTS.length)]),
    }),
  );
  const metal = new THREE.MeshStandardMaterial({ color: '#3d4247', roughness: 0.5, metalness: 0.3 });
  add(instancedChunks('signalPoles', cylinder(0.5, 1).translate(0, 0.5, 0), metal, layout.signalPoles));
  add(instancedChunks('signalArms', box(1, 1, 1), metal, layout.signalArms));
  add(
    instancedChunks('signalHeads', box(1, 1, 1), new THREE.MeshStandardMaterial({ color: '#2b2d24', roughness: 0.6 }), layout.signalHeads),
  );
  const signals = new SignalLayer(layout.signalHeads);
  if (signals.mesh) group.add(signals.mesh);

  return { group, detail: [...shrubs, ...ramps], signals, textures: [grain, fineGrain] };
}

/* Signals --------------------------------------------------------------- */

export const SIGNAL_COLORS = {
  green: new THREE.Color('#38e07a'),
  amber: new THREE.Color('#ffb02e'),
  red: new THREE.Color('#ff3b30'),
  dark: new THREE.Color('#25282b'),
};

/** Lamp state for one SUMO state character. */
export function signalAspect(character: string | undefined): keyof typeof SIGNAL_COLORS {
  if (character === undefined) return 'dark';
  if (character === 'G' || character === 'g') return 'green';
  if (character === 'y' || character === 'Y' || character === 'u') return 'amber';
  if (character === 'r' || character === 'R' || character === 's') return 'red';
  return 'dark';
}

const ASPECT_RANK = { dark: 0, red: 1, amber: 2, green: 3 } as const;
const ASPECT_HEIGHT = { dark: 0, red: 0.36, amber: 0, green: -0.36 } as const;

/** One lit lamp per head, recoloured and moved to its slot when the state changes. */
export class SignalLayer {
  readonly mesh: THREE.InstancedMesh | null;
  private readonly heads: SignalHead[];
  private lastSnapshot: Snapshot | null = null;

  constructor(heads: SignalHead[]) {
    this.heads = heads;
    this.mesh =
      heads.length === 0
        ? null
        : new THREE.InstancedMesh(new THREE.SphereGeometry(0.17, 10, 8), new THREE.MeshBasicMaterial({ toneMapped: false }), heads.length);
    if (this.mesh) {
      this.mesh.name = 'signalLamps';
      this.apply(null);
      this.mesh.computeBoundingSphere();
    }
  }

  /** Recolour from a snapshot; a no-op unless the snapshot changed. */
  update(snapshot: Snapshot | null): void {
    if (!this.mesh || snapshot === this.lastSnapshot) return;
    this.lastSnapshot = snapshot;
    this.apply(snapshot);
  }

  private apply(snapshot: Snapshot | null): void {
    const mesh = this.mesh as THREE.InstancedMesh;
    this.heads.forEach((head, index) => {
      let aspect: keyof typeof SIGNAL_COLORS = 'dark';
      if (snapshot) {
        for (const link of head.links) {
          const light = snapshot.trafficLights.find((entry) => entry.id === link.tlId);
          const candidate = signalAspect(light?.state[link.linkIndex]);
          if (ASPECT_RANK[candidate] > ASPECT_RANK[aspect]) aspect = candidate;
        }
      }
      // Lamps sit on the upstream face of the housing (local -x).
      const cos = Math.cos(head.rotationY);
      const sin = Math.sin(head.rotationY);
      const forward = -0.2;
      composeInto(scratchMatrix, head.x + cos * forward, head.y + ASPECT_HEIGHT[aspect], head.z - sin * forward, head.rotationY);
      mesh.setMatrixAt(index, scratchMatrix);
      mesh.setColorAt(index, SIGNAL_COLORS[aspect]);
    });
    mesh.instanceMatrix.needsUpdate = true;
    if (mesh.instanceColor) mesh.instanceColor.needsUpdate = true;
  }
}

/* Vehicles --------------------------------------------------------------- */

/** Body length (m) per kind; SUMO positions are the front bumper. */
export const VEHICLE_LENGTH_M = [4.6, 12, 1.8] as const;

function carParts(): [THREE.BufferGeometry, THREE.BufferGeometry] {
  const body = merged([
    painted(box(4.5, 0.7, 1.8), '#ffffff', -2.3, 0.62, 0),
    painted(box(2.3, 0.62, 1.6), '#ffffff', -2.55, 1.28, 0),
  ]);
  const wheels = [-0.85, -3.75].flatMap((x) => [-0.84, 0.84].map((z) => painted(wheel(0.34, 0.22), '#1c2022', x, 0.34, z)));
  const details = merged([
    painted(box(2.0, 0.46, 1.64), '#26343d', -2.5, 1.3, 0),
    painted(box(0.06, 0.16, 0.34), '#f4f1df', -0.03, 0.78, 0.6),
    painted(box(0.06, 0.16, 0.34), '#f4f1df', -0.03, 0.78, -0.6),
    painted(box(0.06, 0.12, 0.4), '#9b1c1c', -4.57, 0.86, 0.6),
    painted(box(0.06, 0.12, 0.4), '#9b1c1c', -4.57, 0.86, -0.6),
    ...wheels,
  ]);
  return [body, details];
}

function busParts(): [THREE.BufferGeometry, THREE.BufferGeometry] {
  const body = merged([painted(box(11.9, 2.6, 2.5), '#ffffff', -6, 1.65, 0)]);
  const wheels = [-2.2, -9.1].flatMap((x) => [-1.15, 1.15].map((z) => painted(wheel(0.5, 0.3), '#1c2022', x, 0.5, z)));
  const details = merged([
    painted(box(10.6, 0.9, 2.54), '#22313a', -6.4, 2.2, 0),
    painted(box(0.06, 1.6, 2.2), '#22313a', -0.03, 2.0, 0),
    painted(box(11.4, 0.12, 2.2), '#d9dde0', -6, 3.0, 0),
    painted(box(0.06, 0.4, 1.6), '#f2f0e4', -0.02, 3.0, 0),
    ...wheels,
  ]);
  return [body, details];
}

function bikeParts(): [THREE.BufferGeometry, THREE.BufferGeometry] {
  const body = merged([
    painted(box(0.34, 0.6, 0.42), '#ffffff', -0.95, 1.35, 0),
    painted(new THREE.SphereGeometry(0.16, 8, 6), '#ffffff', -0.85, 1.85, 0),
  ]);
  const ring = (x: number) => painted(new THREE.TorusGeometry(0.33, 0.045, 5, 12), '#1c2022', x, 0.36, 0);
  const details = merged([
    ring(-0.35),
    ring(-1.45),
    painted(box(1.05, 0.06, 0.06), '#5f6b73', -0.9, 0.72, 0),
    painted(box(0.06, 0.7, 0.06), '#5f6b73', -1.05, 0.7, 0),
    painted(box(0.5, 0.5, 0.16), '#3b4148', -0.95, 0.85, 0),
  ]);
  return [body, details];
}

const KIND_PALETTES = [
  ['#e9eef2', '#2d3a46', '#9fb0bf', '#b5352d', '#2e5d8a', '#d8d2c4', '#40464d', '#7a8f6e'],
  ['#f2c14e'],
  ['#2f8f6a', '#3a6fb0', '#c4482c'],
].map((palette) => palette.map((hex) => new THREE.Color(hex)));

export const SPEED_COLORS = {
  stopped: new THREE.Color('#d6453d'),
  slow: new THREE.Color('#eba332'),
  flowing: new THREE.Color('#3fae6a'),
};

/** Speed overlay band from speed / lane limit. */
export function speedBand(speedMps: number, limitMps: number | undefined): keyof typeof SPEED_COLORS {
  if (speedMps <= HALT_SPEED_MPS) return 'stopped';
  const ratio = speedMps / (limitMps && limitMps > 0 ? limitMps : 13.89);
  return ratio < 0.5 ? 'slow' : 'flowing';
}

export interface OverlayState {
  speed: boolean;
  queues: boolean;
}

/** Pooled vehicle instances: two draw calls per silhouette plus one for queue markers. */
export class VehicleLayer {
  readonly group = new THREE.Group();
  private bodies: THREE.InstancedMesh[] = [];
  private details: THREE.InstancedMesh[] = [];
  private queueMarkers!: THREE.InstancedMesh;
  private capacity: number;
  private readonly counts = new Int32Array(3);
  private readonly bodyMaterial = new THREE.MeshStandardMaterial({ roughness: 0.45, metalness: 0.15 });
  private readonly detailMaterial = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.6 });
  private readonly markerGeometry = new THREE.CircleGeometry(1, 20).rotateX(-Math.PI / 2);
  private readonly markerMaterial = new THREE.MeshBasicMaterial({ color: '#e0322b', transparent: true, opacity: 0.55, depthWrite: false });
  private readonly parts = [carParts(), busParts(), bikeParts()];

  constructor(capacity = 256) {
    this.capacity = capacity;
    this.group.name = 'vehicles';
    this.allocate();
  }

  /** Draw calls used by vehicles (for budgets and tests). */
  get drawCalls(): number {
    return this.bodies.length + this.details.length + 1;
  }

  /** (Re)build the pools at the current capacity; only runs when the fleet outgrows them. */
  private allocate(): void {
    for (const mesh of this.group.children as THREE.InstancedMesh[]) mesh.dispose();
    this.group.clear();
    const pool = (geometry: THREE.BufferGeometry, material: THREE.Material) => {
      const mesh = new THREE.InstancedMesh(geometry, material, this.capacity);
      // Instances move every frame; per-mesh bounds would go stale.
      mesh.frustumCulled = false;
      mesh.count = 0;
      mesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage);
      this.group.add(mesh);
      return mesh;
    };
    this.bodies = this.parts.map(([body]) => {
      const mesh = pool(body, this.bodyMaterial);
      mesh.castShadow = true;
      mesh.setColorAt(0, scratchColor.set('#ffffff'));
      return mesh;
    });
    // Body silhouettes cast the shadow; details stay out of the shadow pass.
    this.details = this.parts.map(([, detail]) => pool(detail, this.detailMaterial));
    this.queueMarkers = pool(this.markerGeometry, this.markerMaterial);
    this.queueMarkers.name = 'queueMarkers';
    this.queueMarkers.renderOrder = 1;
  }

  /** Write instance transforms and colours for the current poses. Allocation-free. */
  update(poses: PoseBuffer, overlays: OverlayState, laneLimits: Map<string, number>): void {
    if (poses.count > this.capacity) {
      this.capacity = Math.max(poses.count, this.capacity * 2);
      this.allocate();
    }
    this.counts.fill(0);
    let queued = 0;
    for (let index = 0; index < poses.count; index += 1) {
      const kind = poses.kind[index];
      const slot = this.counts[kind];
      this.counts[kind] = slot + 1;
      const yaw = ((90 - poses.angleDeg[index]) * Math.PI) / 180;
      composeInto(scratchMatrix, poses.x[index], 0.03, -poses.y[index], yaw);
      this.bodies[kind].setMatrixAt(slot, scratchMatrix);
      this.details[kind].setMatrixAt(slot, scratchMatrix);
      const speed = poses.speedMps[index];
      if (overlays.speed) {
        scratchColor.copy(SPEED_COLORS[speedBand(speed, laneLimits.get(poses.laneIds[index]))]);
      } else {
        const palette = KIND_PALETTES[kind];
        scratchColor.copy(palette[hashString(poses.ids[index]) % palette.length]);
      }
      this.bodies[kind].setColorAt(slot, scratchColor);
      if (overlays.queues && speed <= HALT_SPEED_MPS) {
        const back = VEHICLE_LENGTH_M[kind] / 2;
        const radius = kind === KIND_BUS ? 3.2 : kind === KIND_BIKE ? 0.9 : 1.9;
        composeInto(
          scratchMatrix,
          poses.x[index] - Math.cos(yaw) * back,
          0.07,
          -poses.y[index] + Math.sin(yaw) * back,
          yaw,
          radius * 1.4,
          1,
          radius * 0.75,
        );
        this.queueMarkers.setMatrixAt(queued, scratchMatrix);
        queued += 1;
      }
    }
    for (let kind = 0; kind < 3; kind += 1) {
      const body = this.bodies[kind];
      const detail = this.details[kind];
      body.count = this.counts[kind];
      detail.count = this.counts[kind];
      body.instanceMatrix.needsUpdate = true;
      detail.instanceMatrix.needsUpdate = true;
      if (body.instanceColor) body.instanceColor.needsUpdate = true;
    }
    this.queueMarkers.count = queued;
    this.queueMarkers.instanceMatrix.needsUpdate = true;
  }

  dispose(): void {
    for (const mesh of this.group.children as THREE.InstancedMesh[]) mesh.dispose();
    this.parts.flat().forEach((geometry) => geometry.dispose());
    this.markerGeometry.dispose();
    this.markerMaterial.dispose();
    this.bodyMaterial.dispose();
    this.detailMaterial.dispose();
  }
}
