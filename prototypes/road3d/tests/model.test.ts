import assert from 'node:assert/strict';
import test from 'node:test';
import {
  COMPONENT_KINDS,
  createComponent,
  defaultCrossSection,
  positionComponents,
  totalWidth,
  validateCrossSection,
  type RoadCrossSection,
} from '../src/model.ts';

test('default cross-section is centered and totals 29.6 metres', () => {
  const model = defaultCrossSection();
  const positioned = positionComponents(model);
  assert.equal(model.components.length, 13);
  assert.ok(Math.abs(totalWidth(model) - 29.6) < 1e-12);
  assert.ok(Math.abs(positioned[0].left + totalWidth(model) / 2) < 1e-12);
  assert.ok(Math.abs(positioned.at(-1)!.right - totalWidth(model) / 2) < 1e-12);
  assert.equal(validateCrossSection(model).length, 0);
});

test('component offsets preserve order without gaps', () => {
  const model: RoadCrossSection = {
    schemaVersion: 1,
    name: 'Three components',
    length: 20,
    components: [createComponent('a', 'sidewalk'), createComponent('b', 'travel-lane'), createComponent('c', 'median')],
  };
  const [a, b, c] = positionComponents(model);
  assert.ok(Math.abs(a.right - b.left) < 1e-12);
  assert.ok(Math.abs(b.right - c.left) < 1e-12);
  assert.ok(Math.abs(c.center - b.center - (b.component.width + c.component.width) / 2) < 1e-12);
});

test('validation rejects non-finite, duplicate, empty, and oversized input', () => {
  const cases: RoadCrossSection[] = [
    { schemaVersion: 1, name: 'Bad width', length: 20, components: [{ ...createComponent('a', 'travel-lane'), width: Number.NaN }] },
    { schemaVersion: 1, name: 'Duplicate', length: 20, components: [createComponent('a', 'travel-lane'), createComponent('a', 'median')] },
    { schemaVersion: 1, name: 'Empty', length: 20, components: [] },
    { schemaVersion: 1, name: 'Too wide', length: 20, components: Array.from({ length: 5 }, (_, i) => ({ ...createComponent(`c${i}`, 'sidewalk'), width: 30 })) },
  ];
  for (const model of cases) assert.ok(validateCrossSection(model).length > 0);
});

test('every component kind has a positive default width and elevation', () => {
  for (const kind of COMPONENT_KINDS) {
    const component = createComponent(kind, kind);
    assert.ok(component.width > 0);
    assert.ok(component.elevation > 0);
  }
});
