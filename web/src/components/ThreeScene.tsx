import { useEffect, useRef, useState } from 'react';
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import type { RoadAxis, ScenarioPreset, SignalColor } from '../types';
import {
  BIKE_LANE_WIDTH_M,
  BUS_LANE_WIDTH_M,
  ROAD_LENGTH_M,
  createMockVehicles,
  roadWidthM,
  signalAt,
  vehiclePose,
} from '../lib/mockSimulation';
import { Icon } from './Icon';

export type CameraView = 'perspective' | 'top';

interface ThreeSceneProps {
  scenario: ScenarioPreset;
  timeSeconds: number;
  view: CameraView;
  onViewChange: (view: CameraView) => void;
}

interface SignalLight {
  axis: RoadAxis;
  color: SignalColor;
  material: THREE.MeshStandardMaterial;
}

const ACTIVE_COLORS: Record<SignalColor, number> = {
  red: 0xff5d57,
  amber: 0xffc44f,
  green: 0x62d98b,
};

export function ThreeScene({ scenario, timeSeconds, view, onViewChange }: ThreeSceneProps) {
  const mountRef = useRef<HTMLDivElement>(null);
  const cameraRef = useRef<THREE.PerspectiveCamera | null>(null);
  const controlsRef = useRef<OrbitControls | null>(null);
  const timeRef = useRef(timeSeconds);
  const viewRef = useRef(view);
  const [error, setError] = useState<string | null>(null);
  timeRef.current = timeSeconds;
  viewRef.current = view;

  useEffect(() => {
    const mount = mountRef.current;
    if (!mount) return;

    let renderer: THREE.WebGLRenderer;
    try {
      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: false });
    } catch {
      setError('WebGL is unavailable. The mock data and controls still work, but the 3D preview cannot start.');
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
      'Deterministic mock 3D intersection. Drag to orbit and scroll to zoom.',
    );
    mount.appendChild(renderer.domElement);

    const scene = new THREE.Scene();
    scene.background = new THREE.Color('#dce8e3');
    scene.fog = new THREE.Fog('#dce8e3', 115, 230);

    const camera = new THREE.PerspectiveCamera(40, 1, 0.1, 400);
    cameraRef.current = camera;
    if (viewRef.current === 'top') camera.position.set(0, 125, 0.01);
    else camera.position.set(72, 76, 72);

    const controls = new OrbitControls(camera, renderer.domElement);
    controlsRef.current = controls;
    controls.enableDamping = true;
    controls.dampingFactor = 0.08;
    controls.minDistance = 32;
    controls.maxDistance = 170;
    controls.maxPolarAngle = Math.PI / 2.08;
    controls.target.set(0, 0, 0);
    controls.update();

    scene.add(new THREE.HemisphereLight('#f4fff9', '#607064', 2.1));
    const sunlight = new THREE.DirectionalLight('#fff4d8', 3.2);
    sunlight.position.set(-45, 80, 30);
    sunlight.castShadow = true;
    sunlight.shadow.mapSize.set(2048, 2048);
    sunlight.shadow.camera.left = -95;
    sunlight.shadow.camera.right = 95;
    sunlight.shadow.camera.top = 95;
    sunlight.shadow.camera.bottom = -95;
    sunlight.shadow.camera.near = 1;
    sunlight.shadow.camera.far = 180;
    sunlight.shadow.bias = -0.0003;
    scene.add(sunlight);

    const asphalt = new THREE.MeshStandardMaterial({ color: '#3e4b4c', roughness: 0.94 });
    const sidewalk = new THREE.MeshStandardMaterial({ color: '#c8cec7', roughness: 0.9 });
    const whiteLine = new THREE.MeshStandardMaterial({ color: '#f4f1df', roughness: 0.8 });
    const yellowLine = new THREE.MeshStandardMaterial({ color: '#f2c14e', roughness: 0.8 });
    const bikeLaneMaterial = new THREE.MeshStandardMaterial({
      color: '#4f9f78',
      roughness: 0.9,
      transparent: true,
      opacity: 0.78,
    });
    const busLaneMaterial = new THREE.MeshStandardMaterial({
      color: '#b47a42',
      roughness: 0.9,
      transparent: true,
      opacity: 0.62,
    });

    const addBox = (
      width: number,
      height: number,
      depth: number,
      material: THREE.Material,
      x: number,
      y: number,
      z: number,
    ) => {
      const mesh = new THREE.Mesh(new THREE.BoxGeometry(width, height, depth), material);
      mesh.position.set(x, y, z);
      mesh.receiveShadow = true;
      scene.add(mesh);
      return mesh;
    };

    const ground = new THREE.Mesh(
      new THREE.PlaneGeometry(240, 240),
      new THREE.MeshStandardMaterial({ color: '#b7c8b2', roughness: 1 }),
    );
    ground.rotation.x = -Math.PI / 2;
    ground.position.y = -0.16;
    ground.receiveShadow = true;
    scene.add(ground);

    const grid = new THREE.GridHelper(220, 44, '#9fb19e', '#aebfaa');
    grid.position.y = -0.14;
    const gridMaterials = Array.isArray(grid.material) ? grid.material : [grid.material];
    gridMaterials.forEach((material) => {
      material.transparent = true;
      material.opacity = 0.22;
    });
    scene.add(grid);

    const width = roadWidthM(scenario.crossSection);
    const halfIntersection = width / 2;
    const roadEnd = ROAD_LENGTH_M / 2 + 20;
    const outsideLength = roadEnd - halfIntersection;
    const outsideCenter = halfIntersection + outsideLength / 2;

    addBox(roadEnd * 2, 0.16, width, asphalt, 0, 0, 0);
    addBox(width, 0.17, roadEnd * 2, asphalt, 0, 0.005, 0);

    for (const side of [-1, 1]) {
      for (const along of [-1, 1]) {
        addBox(
          outsideLength,
          0.24,
          scenario.crossSection.sidewalkWidthM,
          sidewalk,
          along * outsideCenter,
          0.06,
          side * (halfIntersection + scenario.crossSection.sidewalkWidthM / 2),
        );
        addBox(
          scenario.crossSection.sidewalkWidthM,
          0.24,
          outsideLength,
          sidewalk,
          side * (halfIntersection + scenario.crossSection.sidewalkWidthM / 2),
          0.06,
          along * outsideCenter,
        );
      }
    }

    const addDashedLine = (axis: RoadAxis, lateral: number, side: number) => {
      for (let along = -roadEnd + 3; along < roadEnd; along += 7) {
        if (Math.abs(along) < halfIntersection + 4) continue;
        if (axis === 'ew') addBox(3.4, 0.025, 0.13, whiteLine, along, 0.095, lateral * side);
        else addBox(0.13, 0.025, 3.4, whiteLine, lateral * side, 0.095, along);
      }
    };

    for (const side of [-1, 1]) {
      for (let lane = 1; lane < scenario.crossSection.lanesPerDirection; lane += 1) {
        addDashedLine('ew', lane * scenario.crossSection.laneWidthM, side);
        addDashedLine('ns', lane * scenario.crossSection.laneWidthM, side);
      }
      const generalWidth = scenario.crossSection.lanesPerDirection * scenario.crossSection.laneWidthM;
      if (scenario.crossSection.busLane || scenario.crossSection.bikeLane) {
        addDashedLine('ew', generalWidth, side);
        addDashedLine('ns', generalWidth, side);
      }
      for (const along of [-1, 1]) {
        addBox(outsideLength, 0.025, 0.1, yellowLine, along * outsideCenter, 0.098, side * 0.16);
        addBox(0.1, 0.025, outsideLength, yellowLine, side * 0.16, 0.098, along * outsideCenter);
      }
    }

    if (scenario.crossSection.bikeLane || scenario.crossSection.busLane) {
      const generalWidth = scenario.crossSection.lanesPerDirection * scenario.crossSection.laneWidthM;
      for (const side of [-1, 1]) {
        for (const along of [-1, 1]) {
          if (scenario.crossSection.busLane) {
            const center = generalWidth + BUS_LANE_WIDTH_M / 2;
            addBox(outsideLength, 0.02, BUS_LANE_WIDTH_M, busLaneMaterial, along * outsideCenter, 0.087, side * center);
            addBox(BUS_LANE_WIDTH_M, 0.02, outsideLength, busLaneMaterial, side * center, 0.087, along * outsideCenter);
          }
          if (scenario.crossSection.bikeLane) {
            const center =
              generalWidth +
              (scenario.crossSection.busLane ? BUS_LANE_WIDTH_M : 0) +
              BIKE_LANE_WIDTH_M / 2;
            addBox(outsideLength, 0.022, BIKE_LANE_WIDTH_M, bikeLaneMaterial, along * outsideCenter, 0.09, side * center);
            addBox(BIKE_LANE_WIDTH_M, 0.022, outsideLength, bikeLaneMaterial, side * center, 0.09, along * outsideCenter);
          }
        }
      }
    }

    for (const side of [-1, 1]) {
      for (let stripe = -1; stripe <= 1; stripe += 1) {
        addBox(0.58, 0.025, width - 1.2, whiteLine, side * (halfIntersection + 2 + stripe * 0.85), 0.105, 0);
        addBox(width - 1.2, 0.025, 0.58, whiteLine, 0, 0.105, side * (halfIntersection + 2 + stripe * 0.85));
      }
      addBox(0.32, 0.025, width - 1, whiteLine, side * (halfIntersection + 5.2), 0.105, 0);
      addBox(width - 1, 0.025, 0.32, whiteLine, 0, 0.105, side * (halfIntersection + 5.2));
    }

    const signalLights: SignalLight[] = [];
    const poleMaterial = new THREE.MeshStandardMaterial({ color: '#374745', roughness: 0.7 });
    const housingMaterial = new THREE.MeshStandardMaterial({ color: '#24312f', roughness: 0.8 });
    const addSignal = (axis: RoadAxis, x: number, z: number) => {
      const pole = new THREE.Mesh(new THREE.CylinderGeometry(0.16, 0.2, 5.4, 8), poleMaterial);
      pole.position.set(x, 2.7, z);
      pole.castShadow = true;
      scene.add(pole);
      addBox(0.72, 1.95, 0.65, housingMaterial, x, 5.25, z);
      (['red', 'amber', 'green'] as SignalColor[]).forEach((color, index) => {
        const material = new THREE.MeshStandardMaterial({
          color: '#263633',
          emissive: '#000000',
          roughness: 0.45,
        });
        const light = new THREE.Mesh(new THREE.SphereGeometry(0.2, 12, 8), material);
        light.position.set(x, 5.92 - index * 0.62, z + (axis === 'ew' ? 0.34 : 0));
        if (axis === 'ns') {
          light.position.set(x + 0.34, 5.92 - index * 0.62, z);
        }
        scene.add(light);
        signalLights.push({ axis, color, material });
      });
    };
    for (const side of [-1, 1]) {
      addSignal('ew', side * (halfIntersection + 4.6), halfIntersection + 1.8);
      addSignal('ns', -(halfIntersection + 1.8), side * (halfIntersection + 4.6));
    }

    const buildingMaterials = ['#d7c7ad', '#b8c8c0', '#d8b7a6', '#c4ccd2'].map(
      (color) => new THREE.MeshStandardMaterial({ color, roughness: 0.92 }),
    );
    const roofMaterial = new THREE.MeshStandardMaterial({ color: '#75847c', roughness: 0.95 });
    const treeTrunkMaterial = new THREE.MeshStandardMaterial({ color: '#765b42', roughness: 1 });
    const treeLeafMaterial = new THREE.MeshStandardMaterial({ color: '#527b57', roughness: 1 });
    const buildingPlots = [
      [-39, -38, 16, 13, 12],
      [-62, -35, 13, 18, 17],
      [38, -39, 18, 14, 9],
      [62, -61, 14, 12, 15],
      [-39, 39, 17, 15, 8],
      [-62, 61, 13, 13, 19],
      [39, 39, 15, 17, 14],
      [62, 39, 12, 14, 10],
    ];
    buildingPlots.forEach(([x, z, buildingWidth, depth, height], index) => {
      const building = addBox(
        buildingWidth,
        height,
        depth,
        buildingMaterials[index % buildingMaterials.length],
        x,
        height / 2,
        z,
      );
      building.castShadow = true;
      addBox(buildingWidth + 0.5, 0.45, depth + 0.5, roofMaterial, x, height + 0.2, z);
    });
    for (const [x, z] of [
      [-24, -23], [24, -23], [-24, 23], [24, 23],
      [-48, 18], [48, 18], [-18, 48], [18, -48],
    ]) {
      const trunk = new THREE.Mesh(new THREE.CylinderGeometry(0.22, 0.3, 2.2, 7), treeTrunkMaterial);
      trunk.position.set(x, 1.1, z);
      trunk.castShadow = true;
      scene.add(trunk);
      const crown = new THREE.Mesh(new THREE.IcosahedronGeometry(1.65, 1), treeLeafMaterial);
      crown.position.set(x, 3.1, z);
      crown.castShadow = true;
      scene.add(crown);
    }

    const vehicles = createMockVehicles(scenario.crossSection, scenario.demand, scenario.seed);
    const vehicleGroups = vehicles.map((vehicle) => {
      const group = new THREE.Group();
      const bodyMaterial = new THREE.MeshStandardMaterial({ color: vehicle.color, roughness: 0.65 });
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

      if (vehicle.kind === 'car') {
        addPart(new THREE.BoxGeometry(4.1, 0.9, 1.75), bodyMaterial, 0, 0.75, 0);
        addPart(new THREE.BoxGeometry(2.1, 0.62, 1.5), glassMaterial, -0.2, 1.48, 0);
        for (const x of [-1.25, 1.25]) {
          for (const z of [-0.88, 0.88]) {
            const wheel = addPart(new THREE.CylinderGeometry(0.34, 0.34, 0.22, 10), tireMaterial, x, 0.38, z);
            wheel.rotation.x = Math.PI / 2;
          }
        }
      } else if (vehicle.kind === 'bus') {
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
      scene.add(group);
      return { vehicle, group };
    });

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
      const signal = signalAt(timeRef.current);
      signalLights.forEach((light) => {
        const active = signal[light.axis] === light.color;
        light.material.color.setHex(active ? ACTIVE_COLORS[light.color] : 0x263633);
        light.material.emissive.setHex(active ? ACTIVE_COLORS[light.color] : 0x000000);
        light.material.emissiveIntensity = active ? 1.4 : 0;
      });
      vehicleGroups.forEach(({ vehicle, group }) => {
        const pose = vehiclePose(vehicle, scenario.crossSection, timeRef.current);
        group.position.set(pose.x, 0.08, pose.z);
        group.rotation.y = pose.rotationY;
      });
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
    };
  }, [scenario.crossSection, scenario.demand, scenario.seed]);

  useEffect(() => {
    const camera = cameraRef.current;
    const controls = controlsRef.current;
    if (!camera || !controls) return;
    if (view === 'top') camera.position.set(0, 125, 0.01);
    else camera.position.set(72, 76, 72);
    controls.target.set(0, 0, 0);
    controls.update();
  }, [view]);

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
      <div className="road-label road-label-horizontal">MASSACHUSETTS AVE</div>
      <div className="road-label road-label-vertical">BROADWAY</div>
      <div className="scene-compass"><span>N</span><Icon name="arrow" size={17} /></div>
      <div className="scene-hint">Drag to orbit · Scroll to zoom</div>
      {error && <div className="scene-error" role="alert">{error}</div>}
    </div>
  );
}
