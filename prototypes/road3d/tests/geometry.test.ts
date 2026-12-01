import assert from 'node:assert/strict';
import test from 'node:test';
import * as THREE from 'three';
import { buildRoadGeometry, disposeObject, GROUND_Y } from '../src/geometry.ts';
import { createComponent, defaultCrossSection, totalWidth, type RoadCrossSection } from '../src/model.ts';

test('generated geometry matches the cross-section dimensions and elevations', () => {
  const model: RoadCrossSection = {
    schemaVersion: 1,
    name: 'Simple road',
    length: 40,
    components: [
      { ...createComponent('walk', 'sidewalk'), width: 2 },
      { ...createComponent('bike', 'bike-lane'), width: 1.5 },
      { ...createComponent('lane', 'travel-lane'), width: 3.5 },
      { ...createComponent('median', 'median'), width: 1 },
    ],
  };
  const road = buildRoadGeometry(model);
  const bounds = new THREE.Box3().setFromObject(road);
  const width = totalWidth(model);
  assert.ok(Math.abs(bounds.min.x + width / 2) < 1e-9);
  assert.ok(Math.abs(bounds.max.x - width / 2) < 1e-9);
  assert.ok(Math.abs(bounds.min.z + model.length / 2) < 1e-9);
  assert.ok(Math.abs(bounds.max.z - model.length / 2) < 1e-9);

  const sidewalk = road.getObjectByName('walk') as THREE.Mesh;
  const sidewalkBounds = new THREE.Box3().setFromObject(sidewalk);
  assert.ok(Math.abs(sidewalkBounds.max.y - 0.15) < 1e-6);
  assert.ok(Math.abs(sidewalkBounds.min.y - GROUND_Y) < 1e-6);
  assert.equal(sidewalk.userData.kind, 'sidewalk');
  disposeObject(road);
});

test('default road creates one mesh per component and illustrative markings', () => {
  const model = defaultCrossSection();
  const road = buildRoadGeometry(model);
  assert.equal(road.children.filter((child) => child instanceof THREE.Mesh).length, model.components.length);
  const markings = road.getObjectByName('markings')!;
  assert.ok(markings.children.length > 0);
  assert.ok(markings.children.every((child) => child instanceof THREE.Line));
  disposeObject(road);
});

test('geometry rejects invalid models before allocating road meshes', () => {
  const model = defaultCrossSection();
  model.components[0].width = 0;
  assert.throws(() => buildRoadGeometry(model), /Invalid cross-section: component 1 width/);
});
