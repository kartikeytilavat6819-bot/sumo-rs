import type { BikeFacility, CrossSection, LaneMovement, MedianType } from '../types';
import { BIKE_BUFFER_M, BIKE_LANE_WIDTH_M, BUS_LANE_WIDTH_M, roadWidthM } from '../lib/crossSection';
import { LANE_MOVEMENT_LABELS, LANE_MOVEMENT_NAMES, cycleLaneMovement, laneUses, normalizeLaneMovements } from '../lib/laneMovements';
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
  /** Per-lane movement by approach edge id; without `onChangeLaneMovements` no picker is shown. */
  laneMovements?: Record<string, LaneMovement[]>;
  onChangeLaneMovements?: (laneMovements: Record<string, LaneMovement[]>) => void;
}

type Patch = (next: Partial<CrossSection>) => void;

export function CrossSectionPanel({
  value,
  disabled,
  onChange,
  edges = [],
  overrides = {},
  onChangeOverrides,
  laneMovements = {},
  onChangeLaneMovements,
}: CrossSectionPanelProps) {
  const patch: Patch = (next) => {
    onChange({ ...value, ...next });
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

      {!perApproach && <LaneFields section={value} maxLanes={3} disabled={disabled} patch={patch} />}
      <RoadFields section={value} disabled={disabled} patch={patch} />

      {perApproach ? (
        <ul className="approach-list" aria-label="Approaches">
          {edges.map((edge, index) => {
            const section = approachSection({ crossSection: value, approaches: overrides }, edge.id);
            const custom = overrides[edge.id] !== undefined && !sameRoad(section, value);
            const lanes = section.lanesPerDirection + Number(section.busLane) + Number(section.bikeLane);
            const set = (next: CrossSection | null) => onChangeOverrides(withApproach(overrides, value, edge.id, next));
            const patchEdge: Patch = (next) => set({ ...section, ...next });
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
                    patch={patchEdge}
                  />
                  <FacilityToggles section={section} idPrefix={`${edge.id}-`} disabled={disabled} patch={patchEdge} />
                  {onChangeLaneMovements && (
                    <LaneMovementPicker
                      section={section}
                      stored={laneMovements[edge.id]}
                      disabled={disabled}
                      onCycle={(lane) => onChangeLaneMovements(cycleLaneMovement(laneMovements, edge.id, section, lane))}
                    />
                  )}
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
                        onChange({ ...section, sidewalkPresent: value.sidewalkPresent, sidewalkWidthM: value.sidewalkWidthM });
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
          <FacilityToggles section={value} idPrefix="" disabled={disabled} patch={patch} />
          <div className="derived-value">
            <span>Total road width</span>
            <strong>{roadWidthM(value).toFixed(1)} m</strong>
          </div>
        </>
      )}
      <p className="fine-print">
        Median, sidewalk and curb are design data: the simulated network models lanes only. A buffered or separated bike
        lane is simulated as one lane wide enough for the lane and its buffer. No design-standard determination is made.
      </p>
    </div>
  );
}

interface FieldsProps {
  section: CrossSection;
  disabled: boolean;
  patch: Patch;
}

function LaneFields({ section, maxLanes, disabled, patch }: FieldsProps & { maxLanes: number }) {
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
          onChange={(event) => patch({ lanesPerDirection: Number(event.target.value) })}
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
          onChange={(event) => patch({ laneWidthM: Number(event.target.value) })}
        />
        <span className="field-scale" aria-hidden="true"><span>2.7 m</span><span>4.2 m</span></span>
      </label>
    </>
  );
}

interface LaneMovementPickerProps {
  section: CrossSection;
  stored: LaneMovement[] | undefined;
  disabled: boolean;
  onCycle: (laneIndex: number) => void;
}

/** One button per lane, rightmost first; a click moves that lane to the next movement. */
function LaneMovementPicker({ section, stored, disabled, onCycle }: LaneMovementPickerProps) {
  const uses = laneUses(section);
  return (
    <div className="field">
      <span className="field-heading">
        <span>Lane movements</span>
        <output aria-hidden="true">rightmost lane first</output>
      </span>
      <div className="approach-actions" role="group" aria-label="Lane movements, rightmost lane first">
        {normalizeLaneMovements(section, stored).map((movement, index) => {
          const use = uses[index] === 'general' ? '' : ` (${uses[index]})`;
          return (
            <button
              key={index}
              type="button"
              className="button secondary"
              disabled={disabled}
              title={`Lane ${index + 1}${use}`}
              aria-label={`Lane ${index + 1}${use}: ${LANE_MOVEMENT_NAMES[movement]}`}
              onClick={() => onCycle(index)}
            >
              {LANE_MOVEMENT_LABELS[movement]}
            </button>
          );
        })}
      </div>
    </div>
  );
}

/** The road-wide part of the section: sidewalk, median and curb. */
function RoadFields({ section, disabled, patch }: FieldsProps) {
  return (
    <>
      <label className="toggle-field" htmlFor="sidewalk">
        <span>
          <span className="toggle-title">Sidewalk</span>
          <span className="toggle-detail">both sides · {section.sidewalkWidthM.toFixed(1)} m</span>
        </span>
        <input
          id="sidewalk"
          type="checkbox"
          role="switch"
          checked={section.sidewalkPresent}
          disabled={disabled}
          onChange={(event) => patch({ sidewalkPresent: event.target.checked })}
        />
      </label>

      <label className="field">
        <span className="field-heading">
          <span>Sidewalk width</span>
          <output aria-hidden="true">{section.sidewalkWidthM.toFixed(1)} m</output>
        </span>
        <input
          type="range"
          min="1.2"
          max="4"
          step="0.1"
          value={section.sidewalkWidthM}
          aria-valuetext={`${section.sidewalkWidthM.toFixed(1)} metres`}
          disabled={disabled || !section.sidewalkPresent}
          onChange={(event) => patch({ sidewalkWidthM: Number(event.target.value) })}
        />
        <span className="field-scale" aria-hidden="true"><span>1.2 m</span><span>4.0 m</span></span>
      </label>

      <label className="field">
        <span className="field-heading"><span>Median</span></span>
        <select
          value={section.medianType}
          disabled={disabled}
          onChange={(event) => {
            const medianType = event.target.value as MedianType;
            patch({ medianType, ...(medianType !== 'none' && section.medianWidthM <= 0 ? { medianWidthM: 1.2 } : {}) });
          }}
        >
          <option value="none">None</option>
          <option value="painted">Painted</option>
          <option value="raised">Raised</option>
        </select>
      </label>

      {section.medianType !== 'none' && (
        <label className="field">
          <span className="field-heading">
            <span>Median width</span>
            <output aria-hidden="true">{section.medianWidthM.toFixed(1)} m</output>
          </span>
          <input
            type="range"
            min="0.3"
            max="4"
            step="0.1"
            value={section.medianWidthM}
            aria-valuetext={`${section.medianWidthM.toFixed(1)} metres`}
            disabled={disabled}
            onChange={(event) => patch({ medianWidthM: Number(event.target.value) })}
          />
          <span className="field-scale" aria-hidden="true"><span>0.3 m</span><span>4.0 m</span></span>
        </label>
      )}

      <label className="toggle-field" htmlFor="curb">
        <span>
          <span className="toggle-title">Curb</span>
          <span className="toggle-detail">{section.curbHeightM.toFixed(2)} m high</span>
        </span>
        <input
          id="curb"
          type="checkbox"
          role="switch"
          checked={section.curbPresent}
          disabled={disabled}
          onChange={(event) => patch({ curbPresent: event.target.checked })}
        />
      </label>

      {section.curbPresent && (
        <label className="field">
          <span className="field-heading">
            <span>Curb height</span>
            <output aria-hidden="true">{section.curbHeightM.toFixed(2)} m</output>
          </span>
          <input
            type="range"
            min="0.05"
            max="0.3"
            step="0.01"
            value={section.curbHeightM}
            aria-valuetext={`${section.curbHeightM.toFixed(2)} metres`}
            disabled={disabled}
            onChange={(event) => patch({ curbHeightM: Number(event.target.value) })}
          />
          <span className="field-scale" aria-hidden="true"><span>0.05 m</span><span>0.30 m</span></span>
        </label>
      )}
    </>
  );
}

function FacilityToggles({ section, idPrefix, disabled, patch }: FieldsProps & { idPrefix: string }) {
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
          onChange={(event) => patch({ busLane: event.target.checked })}
        />
      </label>

      <label className="toggle-field" htmlFor={`${idPrefix}bike-lane`}>
        <span>
          <span className="toggle-title"><Icon name="bike" size={17} /> Bicycle lane</span>
          <span className="toggle-detail">{BIKE_LANE_WIDTH_M.toFixed(1)} m · both directions</span>
        </span>
        <input
          id={`${idPrefix}bike-lane`}
          type="checkbox"
          role="switch"
          checked={section.bikeLane}
          disabled={disabled}
          onChange={(event) => patch({ bikeLane: event.target.checked })}
        />
      </label>

      {section.bikeLane && (
        <label className="field">
          <span className="field-heading"><span>Bike facility</span></span>
          <select
            value={section.bikeFacility}
            disabled={disabled}
            onChange={(event) => {
              const bikeFacility = event.target.value as BikeFacility;
              // A buffered lane needs a buffer, so it starts with one.
              patch({
                bikeFacility,
                ...(bikeFacility === 'buffered' && section.bikeBufferM <= 0 ? { bikeBufferM: BIKE_BUFFER_M } : {}),
              });
            }}
          >
            <option value="painted">Painted lane</option>
            <option value="buffered">Buffered lane</option>
            <option value="separated">Separated</option>
          </select>
        </label>
      )}

      {section.bikeLane && section.bikeFacility !== 'painted' && (
        <label className="field">
          <span className="field-heading">
            <span>Buffer width</span>
            <output aria-hidden="true">{section.bikeBufferM.toFixed(1)} m</output>
          </span>
          <input
            type="range"
            min="0.3"
            max={BIKE_LANE_WIDTH_M}
            step="0.1"
            value={section.bikeBufferM > 0 ? section.bikeBufferM : BIKE_BUFFER_M}
            aria-valuetext={`${section.bikeBufferM.toFixed(1)} metres`}
            disabled={disabled}
            onChange={(event) => patch({ bikeBufferM: Number(event.target.value) })}
          />
          <span className="field-scale" aria-hidden="true"><span>0.3 m</span><span>{BIKE_LANE_WIDTH_M.toFixed(1)} m</span></span>
        </label>
      )}
    </>
  );
}
