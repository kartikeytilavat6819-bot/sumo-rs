import * as THREE from 'three';
import {
  COMPONENT_DEFINITIONS,
  positionComponents,
  validateCrossSection,
  type ComponentKind,
  type RoadCrossSection,
} from './model.ts';

export const GROUND_Y = -0.25;

const COMPONENT_COLORS: Record<ComponentKind, number> = {
  sidewalk: 0xa8b0b8,
  'bike-lane': 0x3d9975,
  buffer: 0xd8d0b8,
  parking: 0x4c555e,
  'travel-lane': 0x343c43,
  median: 0x789363,
};

type MarkingStyle = 'none' | 'solid-white' | 'dashed-white' | 'double-yellow';

function markingStyle(left: ComponentKind, right: ComponentKind): MarkingStyle {
  if (left === 'buffer' || right === 'buffer') return 'none';
  if (left === 'median' || right === 'median') return left === right ? 'none' : 'double-yellow';
  if (left === 'bike-lane' || right === 'bike-lane') return 'solid-white';
  if (left === 'travel-lane' && right === 'travel-lane') return 'dashed-white';
  return 'solid-white';
}

function createMarkings(model: RoadCrossSection): THREE.Group {
  const group = new THREE.Group();
  group.name = 'markings';
  const positioned = positionComponents(model);
  const white = 0xf1f3f4;
  const yellow = 0xf2c94c;

  for (let index = 0; index < positioned.length - 1; index += 1) {
    const left = positioned[index].component;
    const right = positioned[index + 1].component;
    const style = markingStyle(left.kind, right.kind);
    if (style === 'none') continue;

    const x = positioned[index].right;
    const y = Math.max(left.elevation, right.elevation) + 0.018;
    const offsets = style === 'double-yellow' ? [-0.075, 0.075] : [0];
    for (const offset of offsets) {
      const geometry = new THREE.BufferGeometry().setFromPoints([
        new THREE.Vector3(x + offset, y, -model.length / 2),
        new THREE.Vector3(x + offset, y, model.length / 2),
      ]);
      const material = style === 'dashed-white'
        ? new THREE.LineDashedMaterial({ color: white, dashSize: 1.8, gapSize: 1.2 })
        : new THREE.LineBasicMaterial({ color: style === 'double-yellow' ? yellow : white });
      const line = new THREE.Line(geometry, material);
      line.name = `${left.id}-${right.id}-${style}-${offset}`;
      if (style === 'dashed-white') line.computeLineDistances();
      group.add(line);
    }
  }
  return group;
}

export function buildRoadGeometry(model: RoadCrossSection): THREE.Group {
  const errors = validateCrossSection(model);
  if (errors.length > 0) throw new Error(`Invalid cross-section: ${errors.join('; ')}`);

  const road = new THREE.Group();
  road.name = 'road';
  for (const { component, center } of positionComponents(model)) {
    const height = component.elevation - GROUND_Y;
    const geometry = new THREE.BoxGeometry(component.width, height, model.length);
    const material = new THREE.MeshStandardMaterial({
      color: COMPONENT_COLORS[component.kind],
      roughness: component.kind === 'bike-lane' ? 0.75 : 0.95,
    });
    const mesh = new THREE.Mesh(geometry, material);
    mesh.name = component.id;
    mesh.position.set(center, GROUND_Y + height / 2, 0);
    mesh.castShadow = true;
    mesh.receiveShadow = true;
    mesh.userData = {
      kind: component.kind,
      label: COMPONENT_DEFINITIONS[component.kind].label,
      width: component.width,
      elevation: component.elevation,
    };
    road.add(mesh);
  }

  // shortcut: markings are illustrative because the prototype model has no travel direction or MUTCD context.
  road.add(createMarkings(model));
  return road;
}

export function disposeObject(root: THREE.Object3D): void {
  const materials = new Set<THREE.Material>();
  root.traverse((object) => {
    if (!(object instanceof THREE.Mesh || object instanceof THREE.Line)) return;
    object.geometry.dispose();
    if (Array.isArray(object.material)) {
      object.material.forEach((material) => materials.add(material));
    } else {
      materials.add(object.material);
    }
  });
  materials.forEach((material) => material.dispose());
}
