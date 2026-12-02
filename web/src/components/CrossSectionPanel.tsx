import type { CrossSection } from '../types';
import { BUS_LANE_WIDTH_M, roadWidthM } from '../lib/crossSection';
import { approachLabel, approachSection, sameRoad, withApproach, type ApproachOverrides, type ScenarioEdge } from '../lib/runLoop';
import { Icon } from './Icon';
import './approaches.css';

interface CrossSectionPanelProps {
  /** The default cross-section of every approach without an override. */
  value: CrossSection;
  disabled: boolean;
  onChange: (value: CrossSection) => void;
  /** Edges of the loaded scenario; with more than one, each approach is edited on its own. */
  edges?: ScenarioEdge[];
  overrides?: ApproachOverrides;
  onChangeOverrides?: (overrides: ApproachOverrides) => void;
}

type Update = <K extends keyof CrossSection>(key: K, next: CrossSection[K]) => void;

export function CrossSectionPanel({ value, disabled, onChange, edges = [], overrides = {}, onChangeOverrides }: CrossSectionPanelProps) {
  const update: Update = (key, next) => {
    onChange({ ...value, [key]: next });
  };
  const perApproach = edges.length > 1 && onChangeOverrides !== undefined;

  return (
    <div className="panel-stack">
      <div className="panel-intro">
        <span className="eyebrow">Road cross-section</span>
        <h2>Geometry</h2>
        <p>Edits apply on the next run, which rebuilds the network. Until then the 3D view and results show the last run.</p>
      </div>

      {disabled && (
        <div className="notice">
          <Icon name="shield" size={16} />
          Baseline is preserved. Select the experiment to make changes.
        </div>
      )}

      {!perApproach && <LaneFields section={value} maxLanes={3} disabled={disabled} update={update} />}

      <label className="field">
        <span className="field-heading">
          <span>Sidewalk width</span>
          <output aria-hidden="true">{value.sidewalkWidthM.toFixed(1)} m</output>
        </span>
        <input
          type="range"
          min="1.2"
          max="4"
          step="0.1"
          value={value.sidewalkWidthM}
          aria-valuetext={`${value.sidewalkWidthM.toFixed(1)} metres`}
          disabled={disabled}
          onChange={(event) => update('sidewalkWidthM', Number(event.target.value))}
        />
        <span className="field-scale" aria-hidden="true"><span>1.2 m</span><span>4.0 m</span></span>
      </label>

      {perApproach ? (
        <ul className="approach-list" aria-label="Approaches">
          {edges.map((edge, index) => {
            const section = approachSection({ crossSection: value, approaches: overrides }, edge.id);
            const custom = overrides[edge.id] !== undefined && !sameRoad(section, value);
            const lanes = section.lanesPerDirection + Number(section.busLane) + Number(section.bikeLane);
            const set = (next: CrossSection | null) => onChangeOverrides(withApproach(overrides, value, edge.id, next));
            const updateEdge: Update = (key, next) => set({ ...section, [key]: next });
            return (
              <li key={edge.id}>
              <details className="approach">
                <summary>
                  <span className="approach-name">{approachLabel(edge, index)}</span>
                  <span className="approach-lanes">
                    {lanes} {lanes === 1 ? 'lane' : 'lanes'}
                    {custom && <span className="approach-custom"> · own design</span>}
                  </span>
                </summary>
                <div className="approach-body">
                  <LaneFields
                    section={section}
                    maxLanes={Math.max(3, section.lanesPerDirection)}
                    disabled={disabled}
                    update={updateEdge}
                  />
                  <FacilityToggles section={section} idPrefix={`${edge.id}-`} disabled={disabled} update={updateEdge} />
                  <div className="derived-value">
                    <span>Road width, both directions</span>
                    <strong>{roadWidthM(section).toFixed(1)} m</strong>
                  </div>
                  <div className="approach-actions">
                    <button
                      type="button"
                      className="button secondary"
                      disabled={disabled}
                      onClick={() => {
                        onChange({ ...section, sidewalkWidthM: value.sidewalkWidthM });
                        onChangeOverrides({});
                      }}
                    >
                      Apply to all approaches
                    </button>
                    {custom && (
                      <button type="button" className="button secondary" disabled={disabled} onClick={() => set(null)}>
                        Reset to default
                      </button>
                    )}
                  </div>
                </div>
              </details>
              </li>
            );
          })}
        </ul>
      ) : (
        <>
          <FacilityToggles section={value} idPrefix="" disabled={disabled} update={update} />
          <div className="derived-value">
            <span>Total road width</span>
            <strong>{roadWidthM(value).toFixed(1)} m</strong>
          </div>
        </>
      )}
      <p className="fine-print">Sidewalk width is not in the scenario model yet, so it is not simulated. No design-standard determination is made.</p>
    </div>
  );
}

interface FieldsProps {
  section: CrossSection;
  disabled: boolean;
  update: Update;
}

function LaneFields({ section, maxLanes, disabled, update }: FieldsProps & { maxLanes: number }) {
  return (
    <>
      <label className="field">
        <span className="field-heading">
          <span>Lanes per direction</span>
          <output aria-hidden="true">{section.lanesPerDirection}</output>
        </span>
        <input
          type="range"
          min="1"
          max={String(maxLanes)}
          step="1"
          value={section.lanesPerDirection}
          aria-valuetext={`${section.lanesPerDirection} ${section.lanesPerDirection === 1 ? 'lane' : 'lanes'}`}
          disabled={disabled}
          onChange={(event) => update('lanesPerDirection', Number(event.target.value))}
        />
        <span className="field-scale" aria-hidden="true"><span>1</span><span>{maxLanes}</span></span>
      </label>

      <label className="field">
        <span className="field-heading">
          <span>General lane width</span>
          <output aria-hidden="true">{section.laneWidthM.toFixed(1)} m</output>
        </span>
        <input
          type="range"
          min="2.7"
          max="4.2"
          step="0.1"
          value={section.laneWidthM}
          aria-valuetext={`${section.laneWidthM.toFixed(1)} metres`}
          disabled={disabled}
          onChange={(event) => update('laneWidthM', Number(event.target.value))}
        />
        <span className="field-scale" aria-hidden="true"><span>2.7 m</span><span>4.2 m</span></span>
      </label>
    </>
  );
}

function FacilityToggles({ section, idPrefix, disabled, update }: FieldsProps & { idPrefix: string }) {
  return (
    <>
      <label className="toggle-field" htmlFor={`${idPrefix}bus-lane`}>
        <span>
          <span className="toggle-title"><Icon name="bus" size={17} /> Bus lane</span>
          <span className="toggle-detail">{BUS_LANE_WIDTH_M.toFixed(1)} m · both directions</span>
        </span>
        <input
          id={`${idPrefix}bus-lane`}
          type="checkbox"
          role="switch"
          checked={section.busLane}
          disabled={disabled}
          onChange={(event) => update('busLane', event.target.checked)}
        />
      </label>

      <label className="toggle-field" htmlFor={`${idPrefix}bike-lane`}>
        <span>
          <span className="toggle-title"><Icon name="bike" size={17} /> Bicycle lane</span>
          <span className="toggle-detail">1.8 m · both directions</span>
        </span>
        <input
          id={`${idPrefix}bike-lane`}
          type="checkbox"
          role="switch"
          checked={section.bikeLane}
          disabled={disabled}
          onChange={(event) => update('bikeLane', event.target.checked)}
        />
      </label>
    </>
  );
}
