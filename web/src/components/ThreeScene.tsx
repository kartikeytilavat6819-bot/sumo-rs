import { useEffect, useRef, useState } from 'react';
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { laneSegments, sumoToWorld, type NetworkScene } from '../lib/netScene';
import type { Frame } from '../lib/timeline';
import { Icon } from './Icon';

export type CameraView = 'perspective' | 'top';

interface ThreeSceneProps {
  /** Network parsed from the bridge scene frame, or null while waiting. */
  network: NetworkScene | null;
  /** Display state at the playhead, interpolated from recorded snapshots. */
  frame: Frame | null;
  view: CameraView;
  onViewChange: (view: CameraView) => void;
  statusLabel: string;
  frameCount: number;
}

interface Focus {
  x: number;
  z: number;
  size: number;
}

const DEFAULT_FOCUS: Focus = { x: 0, z: 0, size: 160 };
const VEHICLE_COLORS = ['#e9b44c', '#55b8c9', '#ef7d63', '#a8c686', '#d7d9e0', '#7f9cf5'];

function focusFor(network: NetworkScene | null): Focus {
  if (!network) return DEFAULT_FOCUS;
  const { minX, minY, maxX, maxY } = network.bounds;
  return {
    x: (minX + maxX) / 2,
    z: -(minY + maxY) / 2,
    size: Math.max(maxX - minX, maxY - minY, 40),
  };
}

function vehicleKind(typeId: string): 'bus' | 'bike' | 'car' {
  if (/bus/i.test(typeId)) return 'bus';
  if (/bike|bicycle|cycle/i.test(typeId)) return 'bike';
  return 'car';
}

function vehicleColor(id: string): string {
  let hash = 0;
  for (let index = 0; index < id.length; index += 1) hash = (hash * 31 + id.charCodeAt(index)) | 0;
  return VEHICLE_COLORS[Math.abs(hash) % VEHICLE_COLORS.length];
}

function buildVehicleMesh(typeId: string, id: string): THREE.Group {
  const kind = vehicleKind(typeId);
  const group = new THREE.Group();
  const color = kind === 'bus' ? '#f2c14e' : kind === 'bike' ? '#58d68d' : vehicleColor(id);
  const bodyMaterial = new THREE.MeshStandardMaterial({ color, roughness: 0.65 });
  const glassMaterial = new THREE.MeshStandardMaterial({ color: '#a9c8ce', roughness: 0.3 });
  const tireMaterial = new THREE.MeshStandardMaterial({ color: '#202726', roughness: 0.95 });
  const addPart = (
    geometry: THREE.BufferGeometry,
    material: THREE.Material,
    x: number,
    y: number,
    z: number,
  ) => {
    const mesh = new THREE.Mesh(geometry, material);
    mesh.position.set(x, y, z);
    mesh.castShadow = true;
    group.add(mesh);
    return mesh;
  };

  if (kind === 'car') {
    addPart(new THREE.BoxGeometry(4.1, 0.9, 1.75), bodyMaterial, 0, 0.75, 0);
    addPart(new THREE.BoxGeometry(2.1, 0.62, 1.5), glassMaterial, -0.2, 1.48, 0);
    for (const x of [-1.25, 1.25]) {
      for (const z of [-0.88, 0.88]) {
        const wheel = addPart(new THREE.CylinderGeometry(0.34, 0.34, 0.22, 10), tireMaterial, x, 0.38, z);
        wheel.rotation.x = Math.PI / 2;
      }
    }
  } else if (kind === 'bus') {
    addPart(new THREE.BoxGeometry(7.2, 1.9, 2.35), bodyMaterial, 0, 1.25, 0);
    addPart(new THREE.BoxGeometry(5.7, 0.65, 2.39), glassMaterial, -0.2, 1.75, 0);
    for (const x of [-2.3, 2.3]) {
      for (const z of [-1.16, 1.16]) {
        const wheel = addPart(new THREE.CylinderGeometry(0.42, 0.42, 0.26, 10), tireMaterial, x, 0.46, z);
        wheel.rotation.x = Math.PI / 2;
      }
    }
  } else {
    addPart(new THREE.BoxGeometry(1.6, 0.45, 0.42), bodyMaterial, 0, 0.65, 0);
    addPart(new THREE.SphereGeometry(0.28, 10, 8), bodyMaterial, 0, 1.35, 0);
    for (const x of [-0.58, 0.58]) {
      const wheel = addPart(new THREE.TorusGeometry(0.32, 0.07, 6, 12), tireMaterial, x, 0.36, 0);
      wheel.rotation.y = Math.PI / 2;
    }
  }
  return group;
}

export function ThreeScene({ network, frame, view, onViewChange, statusLabel, frameCount }: ThreeSceneProps) {
  const mountRef = useRef<HTMLDivElement>(null);
  const cameraRef = useRef<THREE.PerspectiveCamera | null>(null);
  const controlsRef = useRef<OrbitControls | null>(null);
  const focusRef = useRef<Focus>(DEFAULT_FOCUS);
  const frameRef = useRef(frame);
  const [error, setError] = useState<string | null>(null);
  frameRef.current = frame;

  useEffect(() => {
    const mount = mountRef.current;
    if (!mount) return;

    let renderer: THREE.WebGLRenderer;
    try {
      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: false });
    } catch {
      setError('WebGL is unavailable. Playback controls and tables still work, but the 3D view cannot start.');
      return;
    }

    setError(null);
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.1;
    renderer.domElement.setAttribute('role', 'img');
    renderer.domElement.setAttribute(
      'aria-label',
      '3D SUMO network received from the bridge. Drag to orbit and scroll to zoom.',
    );
    mount.appendChild(renderer.domElement);

    const scene = new THREE.Scene();
    scene.background = new THREE.Color('#dce8e3');
    const focus = focusFor(network);
    focusRef.current = focus;
    scene.fog = new THREE.Fog('#dce8e3', focus.size * 1.4, focus.size * 3.2);

    const camera = new THREE.PerspectiveCamera(42, 1, 0.1, focus.size * 8);
    cameraRef.current = camera;

    const controls = new OrbitControls(camera, renderer.domElement);
    controlsRef.current = controls;
    controls.enableDamping = true;
    controls.dampingFactor = 0.08;
    controls.minDistance = Math.max(focus.size * 0.05, 2);
    controls.maxDistance = focus.size * 3;
    controls.maxPolarAngle = Math.PI / 2.05;

    scene.add(new THREE.HemisphereLight('#f4fff9', '#607064', 2.1));
    const sunlight = new THREE.DirectionalLight('#fff4d8', 3.2);
    sunlight.position.set(focus.x - focus.size, focus.size * 1.4, focus.z + focus.size * 0.6);
    sunlight.castShadow = true;
    sunlight.shadow.mapSize.set(2048, 2048);
    sunlight.shadow.camera.left = -focus.size;
    sunlight.shadow.camera.right = focus.size;
    sunlight.shadow.camera.top = focus.size;
    sunlight.shadow.camera.bottom = -focus.size;
    sunlight.shadow.camera.near = 1;
    sunlight.shadow.camera.far = focus.size * 4;
    sunlight.shadow.bias = -0.0003;
    sunlight.target.position.set(focus.x, 0, focus.z);
    scene.add(sunlight.target);
    scene.add(sunlight);

    const ground = new THREE.Mesh(
      new THREE.PlaneGeometry(focus.size * 2.4, focus.size * 2.4),
      new THREE.MeshStandardMaterial({ color: '#b7c8b2', roughness: 1 }),
    );
    ground.rotation.x = -Math.PI / 2;
    ground.position.set(focus.x, -0.16, focus.z);
    ground.receiveShadow = true;
    scene.add(ground);

    const asphalt = new THREE.MeshStandardMaterial({ color: '#48565a', roughness: 0.95 });
    const junctionMaterial = new THREE.MeshStandardMaterial({ color: '#3d4a4d', roughness: 0.95 });
    const addBox = (width: number, depth: number, material: THREE.Material, segment: {
      x: number;
      z: number;
      rotationY: number;
    }) => {
      const mesh = new THREE.Mesh(new THREE.BoxGeometry(width, 0.02, depth), material);
      mesh.position.set(segment.x, 0.02, segment.z);
      mesh.rotation.y = segment.rotationY;
      mesh.receiveShadow = true;
      scene.add(mesh);
    };

    if (network) {
      for (const lane of network.lanes) {
        for (const segment of laneSegments(lane)) {
          addBox(segment.lengthM, segment.widthM, asphalt, segment);
        }
      }
      const junctionSize = Math.max(focus.size * 0.045, 4);
      for (const junction of network.junctions) {
        addBox(junctionSize, junctionSize, junctionMaterial, {
          x: junction.x,
          z: -junction.y,
          rotationY: 0,
        });
      }
    }

    const vehicles = new Map<string, THREE.Group>();
    const resize = () => {
      const width = Math.max(mount.clientWidth, 1);
      const height = Math.max(mount.clientHeight, 1);
      renderer.setSize(width, height, false);
      camera.aspect = width / height;
      camera.updateProjectionMatrix();
    };
    const resizeObserver = new ResizeObserver(resize);
    resizeObserver.observe(mount);
    resize();

    let animationFrame = 0;
    const animate = () => {
      const current = frameRef.current;
      const seen = new Set<string>();
      for (const vehicle of current?.vehicles ?? []) {
        seen.add(vehicle.id);
        let group = vehicles.get(vehicle.id);
        if (!group) {
          group = buildVehicleMesh(vehicle.typeId, vehicle.id);
          vehicles.set(vehicle.id, group);
          scene.add(group);
        }
        const pose = sumoToWorld(vehicle.x, vehicle.y, vehicle.angleDeg);
        group.position.set(pose.x, 0.08, pose.z);
        group.rotation.y = pose.rotationY;
      }
      for (const [id, group] of vehicles) {
        if (seen.has(id)) continue;
        scene.remove(group);
        group.traverse((object) => {
          if (!(object instanceof THREE.Mesh)) return;
          object.geometry.dispose();
          const objectMaterials = Array.isArray(object.material) ? object.material : [object.material];
          objectMaterials.forEach((material) => material.dispose());
        });
        vehicles.delete(id);
      }
      controls.update();
      renderer.render(scene, camera);
      animationFrame = requestAnimationFrame(animate);
    };
    animate();

    return () => {
      cancelAnimationFrame(animationFrame);
      resizeObserver.disconnect();
      controls.dispose();
      const geometries = new Set<THREE.BufferGeometry>();
      const materials = new Set<THREE.Material>();
      scene.traverse((object) => {
        if (object instanceof THREE.Mesh || object instanceof THREE.LineSegments) {
          geometries.add(object.geometry);
          const objectMaterials = Array.isArray(object.material) ? object.material : [object.material];
          objectMaterials.forEach((material) => materials.add(material));
        }
      });
      geometries.forEach((geometry) => geometry.dispose());
      materials.forEach((material) => material.dispose());
      renderer.dispose();
      renderer.domElement.remove();
      cameraRef.current = null;
      controlsRef.current = null;
      vehicles.clear();
    };
  }, [network]);

  useEffect(() => {
    const camera = cameraRef.current;
    const controls = controlsRef.current;
    if (!camera || !controls) return;
    const focus = focusRef.current;
    if (view === 'top') camera.position.set(focus.x, focus.size * 1.6, focus.z + 0.01);
    else camera.position.set(focus.x + focus.size * 0.6, focus.size * 0.75, focus.z + focus.size * 0.6);
    controls.target.set(focus.x, 0, focus.z);
    controls.update();
  }, [view, network]);

  return (
    <div className="scene-wrap">
      <div className="scene-canvas" ref={mountRef} />
      <div className="scene-view-controls" aria-label="Camera view">
        <button
          type="button"
          className={view === 'perspective' ? 'active' : ''}
          aria-pressed={view === 'perspective'}
          onClick={() => onViewChange('perspective')}
        >
          <Icon name="cube" size={15} /> Perspective
        </button>
        <button
          type="button"
          className={view === 'top' ? 'active' : ''}
          aria-pressed={view === 'top'}
          onClick={() => onViewChange('top')}
        >
          <Icon name="top" size={15} /> Top
        </button>
      </div>
      <div className="scene-compass"><span>N</span><Icon name="arrow" size={17} /></div>
      <div className="scene-hint">Drag to orbit · Scroll to zoom</div>
      {!network && (
        <div className="scene-empty" role="status">
          <strong>Waiting for a SUMO network</strong>
          <p>
            {statusLabel}. The viewport draws the first <code>net.xml</code> scene frame the bridge sends.
            {frameCount > 0 ? ` ${frameCount} step frames recorded so far.` : ''}
          </p>
        </div>
      )}
      {error && <div className="scene-error" role="alert">{error}</div>}
    </div>
  );
}
