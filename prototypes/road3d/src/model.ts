// shortcut: prototype schema is local; replace it with the scenario schema when that workstream lands.
export const CROSS_SECTION_SCHEMA_VERSION = 1 as const;

export const COMPONENT_KINDS = [
  'sidewalk',
  'bike-lane',
  'buffer',
  'parking',
  'travel-lane',
  'median',
] as const;

export type ComponentKind = (typeof COMPONENT_KINDS)[number];

export interface CrossSectionComponent {
  id: string;
  kind: ComponentKind;
  width: number;
  elevation: number;
}

export interface RoadCrossSection {
  schemaVersion: typeof CROSS_SECTION_SCHEMA_VERSION;
  name: string;
  length: number;
  components: CrossSectionComponent[];
}

export interface ComponentDefinition {
  label: string;
  defaultWidth: number;
  elevation: number;
}

export const COMPONENT_DEFINITIONS: Record<ComponentKind, ComponentDefinition> = {
  sidewalk: { label: 'Sidewalk', defaultWidth: 2.4, elevation: 0.15 },
  'bike-lane': { label: 'Bike lane', defaultWidth: 1.8, elevation: 0.04 },
  buffer: { label: 'Buffer', defaultWidth: 0.6, elevation: 0.03 },
  parking: { label: 'Parking', defaultWidth: 2.6, elevation: 0.02 },
  'travel-lane': { label: 'Travel lane', defaultWidth: 3.4, elevation: 0.01 },
  median: { label: 'Median', defaultWidth: 1.2, elevation: 0.16 },
};

export interface PositionedComponent {
  component: CrossSectionComponent;
  left: number;
  right: number;
  center: number;
}

export function createComponent(id: string, kind: ComponentKind): CrossSectionComponent {
  const definition = COMPONENT_DEFINITIONS[kind];
  return { id, kind, width: definition.defaultWidth, elevation: definition.elevation };
}

export function defaultCrossSection(): RoadCrossSection {
  const component = (id: string, kind: ComponentKind, width?: number) => {
    const result = createComponent(id, kind);
    if (width !== undefined) result.width = width;
    return result;
  };

  return {
    schemaVersion: CROSS_SECTION_SCHEMA_VERSION,
    name: 'Massachusetts example',
    length: 60,
    components: [
      component('sidewalk-n', 'sidewalk'),
      component('bike-n', 'bike-lane'),
      component('buffer-n', 'buffer'),
      component('parking-n', 'parking'),
      component('lane-n-1', 'travel-lane'),
      component('lane-n-2', 'travel-lane'),
      component('median', 'median'),
      component('lane-s-1', 'travel-lane'),
      component('lane-s-2', 'travel-lane'),
      component('parking-s', 'parking'),
      component('buffer-s', 'buffer'),
      component('bike-s', 'bike-lane'),
      component('sidewalk-s', 'sidewalk'),
    ],
  };
}

export function totalWidth(model: RoadCrossSection): number {
  return model.components.reduce((sum, component) => sum + component.width, 0);
}

export function positionComponents(model: RoadCrossSection): PositionedComponent[] {
  let cursor = -totalWidth(model) / 2;
  return model.components.map((component) => {
    const left = cursor;
    cursor += component.width;
    return { component, left, right: cursor, center: left + component.width / 2 };
  });
}

export function validateCrossSection(model: RoadCrossSection): string[] {
  const errors: string[] = [];
  if (model.schemaVersion !== CROSS_SECTION_SCHEMA_VERSION) errors.push('unsupported schema version');
  if (!model.name.trim() || model.name.length > 80) errors.push('name must contain 1–80 characters');
  if (!Number.isFinite(model.length) || model.length < 10 || model.length > 500) {
    errors.push('length must be between 10 and 500 metres');
  }
  if (model.components.length < 1 || model.components.length > 24) {
    errors.push('cross-section must contain 1–24 components');
  }
  if (totalWidth(model) > 120) errors.push('total width must not exceed 120 metres');

  const ids = new Set<string>();
  for (const [index, component] of model.components.entries()) {
    const label = `component ${index + 1}`;
    if (!component.id.trim() || ids.has(component.id)) errors.push(`${label} has an empty or duplicate id`);
    ids.add(component.id);
    if (!COMPONENT_KINDS.includes(component.kind)) errors.push(`${label} has an unsupported kind`);
    if (!Number.isFinite(component.width) || component.width < 0.25 || component.width > 50) {
      errors.push(`${label} width must be between 0.25 and 50 metres`);
    }
    if (!Number.isFinite(component.elevation) || component.elevation < 0 || component.elevation > 3) {
      errors.push(`${label} elevation must be between 0 and 3 metres`);
    }
  }
  return errors;
}
