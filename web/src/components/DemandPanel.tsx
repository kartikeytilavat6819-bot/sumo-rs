import type { DemandSettings } from '../types';
import { createMockVehicles } from '../lib/mockSimulation';
import { Icon } from './Icon';

interface DemandPanelProps {
  value: DemandSettings;
  crossSection: import('../types').CrossSection;
  seed: number;
  disabled: boolean;
  onChange: (value: DemandSettings) => void;
}

export function DemandPanel({ value, crossSection, seed, disabled, onChange }: DemandPanelProps) {
  const vehicles = createMockVehicles(crossSection, value, seed);
  const update = <K extends keyof DemandSettings>(key: K, next: DemandSettings[K]) => {
    onChange({ ...value, [key]: next });
  };

  return (
    <div className="panel-stack">
      <div className="panel-intro">
        <span className="eyebrow">Traffic demand</span>
        <h2>Demand</h2>
        <p>Controls the density of vehicles in the deterministic mock preview.</p>
      </div>

      {disabled && (
        <div className="notice">
          <Icon name="shield" size={16} />
          Baseline demand is read-only.
        </div>
      )}

      <label className="field">
        <span className="field-heading">
          <span>Passenger vehicles</span>
          <output>{value.passengerVehiclesPerHour.toLocaleString('en-US')} veh/h</output>
        </span>
        <input
          type="range"
          min="300"
          max="1600"
          step="20"
          value={value.passengerVehiclesPerHour}
          disabled={disabled}
          onChange={(event) => update('passengerVehiclesPerHour', Number(event.target.value))}
        />
        <span className="field-scale"><span>300</span><span>1,600</span></span>
      </label>

      <label className="field">
        <span className="field-heading">
          <span>Bus trips</span>
          <output>{value.busesPerHour} buses/h</output>
        </span>
        <input
          type="range"
          min="0"
          max="60"
          step="1"
          value={value.busesPerHour}
          disabled={disabled}
          onChange={(event) => update('busesPerHour', Number(event.target.value))}
        />
        <span className="field-scale"><span>0</span><span>60</span></span>
      </label>

      <div className="derived-value">
        <span>Visible mock vehicles</span>
        <strong>{vehicles.length}</strong>
      </div>
      <div className="mini-stat-grid">
        <div><span>Cars</span><strong>{vehicles.filter((vehicle) => vehicle.kind === 'car').length}</strong></div>
        <div><span>Buses</span><strong>{vehicles.filter((vehicle) => vehicle.kind === 'bus').length}</strong></div>
        <div><span>Bikes</span><strong>{vehicles.filter((vehicle) => vehicle.kind === 'bike').length}</strong></div>
      </div>
      <p className="fine-print">Demand changes do not recalculate the illustrative metrics.</p>
    </div>
  );
}
