import type { DemandSettings } from '../types';
import { Icon } from './Icon';

interface DemandPanelProps {
  value: DemandSettings;
  disabled: boolean;
  onChange: (value: DemandSettings) => void;
}

export function DemandPanel({ value, disabled, onChange }: DemandPanelProps) {
  const update = <K extends keyof DemandSettings>(key: K, next: DemandSettings[K]) => {
    onChange({ ...value, [key]: next });
  };
  const vehiclesPerHour = value.passengerVehiclesPerHour + value.busesPerHour;

  return (
    <div className="panel-stack">
      <div className="panel-intro">
        <span className="eyebrow">Traffic demand</span>
        <h2>Demand</h2>
        <p>Design preview: not simulated in this build. Nothing here is sent to the simulation.</p>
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
          <output aria-hidden="true">{value.passengerVehiclesPerHour.toLocaleString('en-US')} veh/h</output>
        </span>
        <input
          type="range"
          min="300"
          max="1600"
          step="20"
          value={value.passengerVehiclesPerHour}
          aria-valuetext={`${value.passengerVehiclesPerHour.toLocaleString('en-US')} vehicles per hour`}
          disabled={disabled}
          onChange={(event) => update('passengerVehiclesPerHour', Number(event.target.value))}
        />
        <span className="field-scale" aria-hidden="true"><span>300</span><span>1,600</span></span>
      </label>

      <label className="field">
        <span className="field-heading">
          <span>Bus trips</span>
          <output aria-hidden="true">{value.busesPerHour} buses/h</output>
        </span>
        <input
          type="range"
          min="0"
          max="60"
          step="1"
          value={value.busesPerHour}
          aria-valuetext={`${value.busesPerHour} buses per hour`}
          disabled={disabled}
          onChange={(event) => update('busesPerHour', Number(event.target.value))}
        />
        <span className="field-scale" aria-hidden="true"><span>0</span><span>60</span></span>
      </label>

      <div className="derived-value">
        <span>Design demand</span>
        <strong>{vehiclesPerHour.toLocaleString('en-US')} veh/h</strong>
      </div>
      <div className="mini-stat-grid">
        <div><span>Cars / h</span><strong>{value.passengerVehiclesPerHour.toLocaleString('en-US')}</strong></div>
        <div><span>Buses / h</span><strong>{value.busesPerHour}</strong></div>
        <div><span>Per 15 min</span><strong>{Math.round(vehiclesPerHour / 4)}</strong></div>
      </div>
      <p className="fine-print">
        The simulation only streams recorded steps today; there is no way to request a run with this demand yet.
      </p>
    </div>
  );
}
