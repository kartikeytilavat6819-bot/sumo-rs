import './style.css';
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { buildRoadGeometry, disposeObject, GROUND_Y } from './geometry.ts';
import {
  COMPONENT_DEFINITIONS,
  COMPONENT_KINDS,
  createComponent,
  defaultCrossSection,
  totalWidth,
  validateCrossSection,
  type ComponentKind,
} from './model.ts';

function byId<T extends HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) throw new Error(`Missing interface element #${id}`);
  return element as T;
}

const componentList = byId<HTMLDivElement>('component-list');
const lengthInput = byId<HTMLInputElement>('segment-length');
const addKindInput = byId<HTMLSelectElement>('add-kind');
const statusElement = byId<HTMLSpanElement>('status');
const totalWidthElement = byId<HTMLElement>('total-width');
const travelLanesElement = byId<HTMLElement>('travel-lanes');
const bikeLanesElement = byId<HTMLElement>('bike-lanes');

let model = defaultCrossSection();
let road: THREE.Group | null = null;

function setStatus(message: string, isError = false): void {
  statusElement.textContent = message;
  statusElement.classList.toggle('error', isError);
}

function updateSummary(): void {
  const errors = validateCrossSection(model);
  if (errors.length > 0) {
    totalWidthElement.textContent = '—';
    travelLanesElement.textContent = '—';
    bikeLanesElement.textContent = '—';
    return;
  }
  totalWidthElement.textContent = `${totalWidth(model).toFixed(2)} m`;
  travelLanesElement.textContent = String(model.components.filter((component) => component.kind === 'travel-lane').length);
  bikeLanesElement.textContent = String(model.components.filter((component) => component.kind === 'bike-lane').length);
}

function renderEditor(): void {
  componentList.replaceChildren();
  model.components.forEach((component, index) => {
    const definition = COMPONENT_DEFINITIONS[component.kind];
    const row = document.createElement('div');
    row.className = 'component-row';

    const number = document.createElement('span');
    number.className = 'component-number';
    number.textContent = String(index + 1);
    number.setAttribute('aria-hidden', 'true');

    const widthLabel = document.createElement('label');
    const widthText = document.createElement('span');
    widthText.className = 'sr-only';
    widthText.textContent = `${definition.label} ${index + 1} width in metres`;
    const widthInput = document.createElement('input');
    widthInput.type = 'number';
    widthInput.min = '0.25';
    widthInput.max = '50';
    widthInput.step = '0.1';
    widthInput.value = String(component.width);
    widthInput.setAttribute('aria-label', `${definition.label} ${index + 1} width in metres`);
    widthInput.addEventListener('input', () => {
      component.width = widthInput.valueAsNumber;
      refresh();
    });
    widthLabel.append(widthText, widthInput);

    const kindLabel = document.createElement('label');
    const kindText = document.createElement('span');
    kindText.className = 'sr-only';
    kindText.textContent = `Component ${index + 1} type`;
    const kindInput = document.createElement('select');
    kindInput.setAttribute('aria-label', `Component ${index + 1} type`);
    for (const kind of COMPONENT_KINDS) {
      const option = document.createElement('option');
      option.value = kind;
      option.textContent = COMPONENT_DEFINITIONS[kind].label;
      kindInput.append(option);
    }
    kindInput.value = component.kind;
    kindInput.addEventListener('change', () => {
      component.kind = kindInput.value as ComponentKind;
      component.elevation = COMPONENT_DEFINITIONS[component.kind].elevation;
      refresh();
    });
    kindLabel.append(kindText, kindInput);

    const actions = document.createElement('div');
    actions.className = 'row-actions';
    const move = (label: string, symbol: string, offset: number) => {
      const button = document.createElement('button');
      button.type = 'button';
      button.className = 'icon-button';
      button.textContent = symbol;
      button.setAttribute('aria-label', `${label} ${definition.label} ${index + 1}`);
      button.title = label;
      button.disabled = offset < 0 ? index === 0 : index === model.components.length - 1;
      button.addEventListener('click', () => {
        const destination = index + offset;
        [model.components[index], model.components[destination]] = [model.components[destination], model.components[index]];
        renderEditor();
        refresh();
      });
      actions.append(button);
    };
    move('Move up', '↑', -1);
    move('Move down', '↓', 1);

    const remove = document.createElement('button');
    remove.type = 'button';
    remove.className = 'icon-button danger';
    remove.textContent = '×';
    remove.setAttribute('aria-label', `Remove ${definition.label} ${index + 1}`);
    remove.title = 'Remove';
    remove.disabled = model.components.length === 1;
    remove.addEventListener('click', () => {
      model.components.splice(index, 1);
      renderEditor();
      refresh();
    });
    actions.append(remove);

    row.append(number, widthLabel, kindLabel, actions);
    componentList.append(row);
  });
}

function nextComponentId(): string {
  let index = 1;
  while (model.components.some((component) => component.id === `component-${index}`)) index += 1;
  return `component-${index}`;
}

byId<HTMLButtonElement>('add-component').addEventListener('click', () => {
  const kind = addKindInput.value as ComponentKind;
  const component = createComponent(nextComponentId(), kind);
  let insertionIndex = model.components.length;
  if (kind !== 'sidewalk') {
    for (let index = model.components.length - 1; index >= 0; index -= 1) {
      if (model.components[index].kind === 'sidewalk') {
        insertionIndex = index;
        break;
      }
    }
  }
  model.components.splice(insertionIndex, 0, component);
  renderEditor();
  refresh();
});

lengthInput.addEventListener('input', () => {
  model.length = lengthInput.valueAsNumber;
  refresh();
});

byId<HTMLButtonElement>('reset-model').addEventListener('click', () => {
  model = defaultCrossSection();
  lengthInput.value = String(model.length);
  renderEditor();
  refresh();
});

const sceneContainer = byId<HTMLDivElement>('scene');
let renderer: THREE.WebGLRenderer;
try {
  renderer = new THREE.WebGLRenderer({ antialias: true });
} catch (error) {
  setStatus(`WebGL could not start: ${error instanceof Error ? error.message : String(error)}`, true);
  throw error;
}
renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
renderer.shadowMap.enabled = true;
renderer.shadowMap.type = THREE.PCFSoftShadowMap;
renderer.outputColorSpace = THREE.SRGBColorSpace;
renderer.toneMapping = THREE.ACESFilmicToneMapping;
renderer.toneMappingExposure = 1.05;
renderer.domElement.setAttribute('aria-label', 'Generated 3D road segment');
sceneContainer.append(renderer.domElement);

const scene = new THREE.Scene();
scene.background = new THREE.Color(0xdde7ec);
scene.fog = new THREE.Fog(0xdde7ec, 90, 190);

const camera = new THREE.PerspectiveCamera(45, 1, 0.1, 400);
const controls = new OrbitControls(camera, renderer.domElement);
controls.enableDamping = true;
controls.dampingFactor = 0.08;
controls.minDistance = 12;
controls.maxDistance = 160;
controls.maxPolarAngle = Math.PI / 2.02;
controls.target.set(0, 0, 0);

function setCameraView(view: 'perspective' | 'top'): void {
  if (view === 'top') camera.position.set(0, 80, 0.01);
  else camera.position.set(42, 30, 42);
  controls.target.set(0, 0, 0);
  controls.update();
}

scene.add(new THREE.HemisphereLight(0xffffff, 0x52606d, 2.3));
const sunlight = new THREE.DirectionalLight(0xffffff, 2.8);
sunlight.position.set(-25, 45, 20);
sunlight.castShadow = true;
sunlight.shadow.mapSize.set(2048, 2048);
sunlight.shadow.camera.left = -55;
sunlight.shadow.camera.right = 55;
sunlight.shadow.camera.top = 55;
sunlight.shadow.camera.bottom = -55;
sunlight.shadow.camera.near = 1;
sunlight.shadow.camera.far = 120;
scene.add(sunlight);

const ground = new THREE.Mesh(
  new THREE.PlaneGeometry(220, 220),
  new THREE.MeshStandardMaterial({ color: 0xcbd6dc, roughness: 1 }),
);
ground.rotation.x = -Math.PI / 2;
ground.position.y = GROUND_Y;
ground.receiveShadow = true;
scene.add(ground);

const grid = new THREE.GridHelper(120, 60, 0x98aab5, 0xb4c4cd);
grid.position.y = GROUND_Y + 0.005;
scene.add(grid);

function refresh(): void {
  updateSummary();
  const errors = validateCrossSection(model);
  if (errors.length > 0) {
    setStatus(errors.join('; '), true);
    return;
  }
  if (road) {
    scene.remove(road);
    disposeObject(road);
  }
  road = buildRoadGeometry(model);
  scene.add(road);
  setStatus('');
}

function resize(): void {
  const width = sceneContainer.clientWidth;
  const height = sceneContainer.clientHeight;
  if (width === 0 || height === 0) return;
  renderer.setSize(width, height);
  camera.aspect = width / height;
  camera.updateProjectionMatrix();
}

new ResizeObserver(resize).observe(sceneContainer);
document.querySelectorAll<HTMLButtonElement>('[data-view]').forEach((button) => {
  button.addEventListener('click', () => setCameraView(button.dataset.view as 'perspective' | 'top'));
});

renderEditor();
refresh();
setCameraView('perspective');
resize();
renderer.setAnimationLoop(() => {
  controls.update();
  renderer.render(scene, camera);
});
