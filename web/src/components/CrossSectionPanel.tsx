import type { CrossSection } from '../types';
import { BUS_LANE_WIDTH_M, roadWidthM } from '../lib/crossSection';
import { Icon } from './Icon';

interface CrossSectionPanelProps {
  value: CrossSection;
  disabled: boolean;
  onChange: (value: CrossSection) => void;
}

export function CrossSectionPanel({ value, disabled, onChange }: CrossSectionPanelProps) {
  const update = <K extends keyof CrossSection>(key: K, next: CrossSection[K]) => {
    onChange({ ...value, [key]: next });
  };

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

      <label className="field">
        <span className="field-heading">
          <span>Lanes per direction</span>
          <output aria-hidden="true">{value.lanesPerDirection}</output>
        </span>
        <input
          type="range"
          min="1"
          max="3"
          step="1"
          value={value.lanesPerDirection}
          aria-valuetext={`${value.lanesPerDirection} ${value.lanesPerDirection === 1 ? 'lane' : 'lanes'}`}
          disabled={disabled}
          onChange={(event) => update('lanesPerDirection', Number(event.target.value))}
        />
        <span className="field-scale" aria-hidden="true"><span>1</span><span>3</span></span>
      </label>

      <label className="field">
        <span className="field-heading">
          <span>General lane width</span>
          <output aria-hidden="true">{value.laneWidthM.toFixed(1)} m</output>
        </span>
        <input
          type="range"
          min="2.7"
          max="4.2"
          step="0.1"
          value={value.laneWidthM}
          aria-valuetext={`${value.laneWidthM.toFixed(1)} metres`}
          disabled={disabled}
          onChange={(event) => update('laneWidthM', Number(event.target.value))}
        />
        <span className="field-scale" aria-hidden="true"><span>2.7 m</span><span>4.2 m</span></span>
      </label>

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

      <label className="toggle-field" htmlFor="bus-lane">
        <span>
          <span className="toggle-title"><Icon name="bus" size={17} /> Bus lane</span>
          <span className="toggle-detail">{BUS_LANE_WIDTH_M.toFixed(1)} m · both directions</span>
        </span>
        <input
          id="bus-lane"
          type="checkbox"
          role="switch"
          checked={value.busLane}
          disabled={disabled}
          onChange={(event) => update('busLane', event.target.checked)}
        />
      </label>

      <label className="toggle-field" htmlFor="bike-lane">
        <span>
          <span className="toggle-title"><Icon name="bike" size={17} /> Bicycle lane</span>
          <span className="toggle-detail">1.8 m · both directions</span>
        </span>
        <input
          id="bike-lane"
          type="checkbox"
          role="switch"
          checked={value.bikeLane}
          disabled={disabled}
          onChange={(event) => update('bikeLane', event.target.checked)}
        />
      </label>

      <div className="derived-value">
        <span>Total road width</span>
        <strong>{roadWidthM(value).toFixed(1)} m</strong>
      </div>
      <p className="fine-print">Sidewalk width is not in the scenario model yet, so it is not simulated. No design-standard determination is made.</p>
    </div>
  );
}
