import { useEffect, useState } from 'react';
import { baselineScenario, freshExperiment } from './data/mockScenario';
import { formatClock } from './lib/format';
import { signalAt } from './lib/mockSimulation';
import type { CrossSection, DemandSettings, ScenarioKind, ScenarioPreset } from './types';
import { CrossSectionPanel } from './components/CrossSectionPanel';
import { DemandPanel } from './components/DemandPanel';
import { Icon, type IconName } from './components/Icon';
import { MetricsPanel } from './components/MetricsPanel';
import { StandardsPanel } from './components/StandardsPanel';
import { ThreeScene, type CameraView } from './components/ThreeScene';

type PanelTab = 'geometry' | 'demand' | 'standards';

const NAV_ITEMS: { id: PanelTab; label: string; icon: IconName; badge?: string }[] = [
  { id: 'geometry', label: 'Cross-section', icon: 'road' },
  { id: 'demand', label: 'Demand', icon: 'layers' },
  { id: 'standards', label: 'Standards', icon: 'shield', badge: '4' },
];

export function App() {
  const [scenarioKind, setScenarioKind] = useState<ScenarioKind>('experiment');
  const [experiment, setExperiment] = useState<ScenarioPreset>(freshExperiment);
  const [panelTab, setPanelTab] = useState<PanelTab>('geometry');
  const [timeSeconds, setTimeSeconds] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [speed, setSpeed] = useState(1);
  const [view, setView] = useState<CameraView>('perspective');
  const scenario = scenarioKind === 'baseline' ? baselineScenario : experiment;
  const isBaseline = scenarioKind === 'baseline';
  const signal = signalAt(timeSeconds);

  useEffect(() => {
    if (!playing) return;
    let frame = 0;
    let previous = performance.now();
    let accumulator = 0;
    const tick = (now: number) => {
      accumulator += Math.min((now - previous) / 1000, 0.25);
      previous = now;
      if (accumulator >= 0.1) {
        const steps = Math.floor(accumulator / 0.1);
        accumulator -= steps * 0.1;
        setTimeSeconds((current) => Math.min(scenario.durationSeconds, current + steps * 0.1 * speed));
      }
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [playing, scenario.durationSeconds, speed]);

  useEffect(() => {
    if (timeSeconds >= scenario.durationSeconds) setPlaying(false);
  }, [scenario.durationSeconds, timeSeconds]);

  const selectScenario = (kind: ScenarioKind) => {
    setScenarioKind(kind);
    setTimeSeconds(0);
    setPlaying(false);
  };

  const resetExperiment = () => {
    setExperiment(freshExperiment());
    setTimeSeconds(0);
    setPlaying(false);
  };

  const updateCrossSection = (crossSection: CrossSection) => {
    setExperiment((current) => ({ ...current, crossSection }));
  };

  const updateDemand = (demand: DemandSettings) => {
    setExperiment((current) => ({ ...current, demand }));
  };

  return (
    <div className="app-shell">
      <header className="topbar">
        <a className="brand" href="#workspace" aria-label="SUMO Lab workspace">
          <span className="brand-mark"><Icon name="road" size={23} /></span>
          <span>SUMO <strong>Lab</strong></span>
        </a>
        <div className="topbar-divider" />
        <div className="workspace-name">
          <span>Massachusetts pilot</span>
          <span className="workspace-subtitle">Signalized intersection study</span>
        </div>
        <div className="topbar-actions">
          <span className="mock-workspace"><span /> Mock workspace</span>
          <span className="version-label">Scaffold v0.1</span>
        </div>
      </header>

      <aside className="sidebar">
        <div className="sidebar-section">
          <span className="sidebar-label">Scenarios</span>
          <button
            type="button"
            className={`scenario-button ${isBaseline ? 'active' : ''}`}
            onClick={() => selectScenario('baseline')}
            aria-pressed={isBaseline}
          >
            <span className="scenario-icon"><Icon name="shield" size={17} /></span>
            <span><strong>Baseline</strong><small>Preserved</small></span>
            <span className="scenario-radio" />
          </button>
          <button
            type="button"
            className={`scenario-button ${!isBaseline ? 'active' : ''}`}
            onClick={() => selectScenario('experiment')}
            aria-pressed={!isBaseline}
          >
            <span className="scenario-icon experiment"><Icon name="layers" size={17} /></span>
            <span><strong>Experiment</strong><small>Editable</small></span>
            <span className="scenario-radio" />
          </button>
        </div>

        <nav className="sidebar-section" aria-label="Workspace panels">
          <span className="sidebar-label">Design tools</span>
          {NAV_ITEMS.map((item) => (
            <button
              type="button"
              key={item.id}
              className={`nav-item ${panelTab === item.id ? 'active' : ''}`}
              onClick={() => setPanelTab(item.id)}
              aria-current={panelTab === item.id ? 'page' : undefined}
            >
              <Icon name={item.icon} size={18} />
              <span>{item.label}</span>
              {item.badge && <span className="nav-badge">{item.badge}</span>}
            </button>
          ))}
        </nav>

        <div className="sidebar-spacer" />
        <div className="engine-status">
          <span className="eyebrow">Simulation engine</span>
          <div><span className="status-dot offline" /> Not connected</div>
          <p>No connection to SUMO. This workspace uses deterministic mock data.</p>
        </div>
        <div className="sidebar-footer">
          <Icon name="info" size={15} />
          <span>Product scaffold · P08</span>
        </div>
      </aside>

      <main className="main-content" id="workspace">
        <div className="page-heading">
          <div>
            <div className="breadcrumb">Projects <span>/</span> Massachusetts pilot</div>
            <h1>{scenario.name}</h1>
            <p>{scenario.location} <span>·</span> Seed {scenario.seed} <span>·</span> 15 min</p>
          </div>
          <div className="page-actions">
            {!isBaseline && (
              <button type="button" className="button secondary" onClick={resetExperiment}>
                <Icon name="reset" size={16} /> Reset experiment
              </button>
            )}
            <span className={`scenario-pill ${isBaseline ? 'baseline' : 'experiment'}`}>
              <Icon name={isBaseline ? 'shield' : 'layers'} size={15} />
              {isBaseline ? 'Baseline · read-only' : 'Experiment · editable'}
            </span>
          </div>
        </div>

        <div className="workspace-grid">
          <section className="viewport-card" aria-labelledby="viewport-heading">
            <div className="viewport-header">
              <div>
                <span className="eyebrow">Deterministic preview</span>
                <h2 id="viewport-heading">Intersection view</h2>
              </div>
              <span className="signal-status">
                <span className="signal-pair" aria-label={`North–south ${signal.ns}; east–west ${signal.ew}`}>
                  <i className={`signal-${signal.ns}`} /><i className={`signal-${signal.ew}`} />
                </span>
                {signal.label}
              </span>
            </div>
            <ThreeScene scenario={scenario} timeSeconds={timeSeconds} view={view} onViewChange={setView} />
            <div className="playback-bar">
              <button
                type="button"
                className="play-button"
                onClick={() => {
                  if (timeSeconds >= scenario.durationSeconds) setTimeSeconds(0);
                  setPlaying((current) => !current);
                }}
                aria-label={playing ? 'Pause mock preview' : 'Play mock preview'}
              >
                <Icon name={playing ? 'pause' : 'play'} size={18} />
              </button>
              <button
                type="button"
                className="icon-button"
                onClick={() => { setTimeSeconds(0); setPlaying(false); }}
                aria-label="Reset playback"
                title="Reset playback"
              >
                <Icon name="reset" size={17} />
              </button>
              <span className="playback-time">{formatClock(timeSeconds)}</span>
              <input
                className="timeline"
                type="range"
                min="0"
                max={scenario.durationSeconds}
                step="0.1"
                value={timeSeconds}
                aria-label="Preview timeline"
                onChange={(event) => setTimeSeconds(Number(event.target.value))}
              />
              <span className="playback-time duration">{formatClock(scenario.durationSeconds)}</span>
              <label className="speed-control">
                <span className="sr-only">Playback speed</span>
                <select value={speed} onChange={(event) => setSpeed(Number(event.target.value))}>
                  <option value="0.5">0.5×</option>
                  <option value="1">1×</option>
                  <option value="2">2×</option>
                  <option value="4">4×</option>
                </select>
              </label>
            </div>
          </section>

          <aside className="inspector-card" aria-label="Design inspector">
            <div className="inspector-tabs" role="tablist" aria-label="Inspector panels">
              {NAV_ITEMS.map((item) => (
                <button
                  type="button"
                  role="tab"
                  key={item.id}
                  aria-selected={panelTab === item.id}
                  aria-controls={`panel-${item.id}`}
                  id={`tab-${item.id}`}
                  className={panelTab === item.id ? 'active' : ''}
                  onClick={() => setPanelTab(item.id)}
                >
                  <Icon name={item.icon} size={16} />
                  <span>{item.id === 'geometry' ? 'Geometry' : item.label}</span>
                </button>
              ))}
            </div>
            <div
              className="inspector-content"
              role="tabpanel"
              id={`panel-${panelTab}`}
              aria-labelledby={`tab-${panelTab}`}
            >
              {panelTab === 'geometry' && (
                <CrossSectionPanel value={scenario.crossSection} disabled={isBaseline} onChange={updateCrossSection} />
              )}
              {panelTab === 'demand' && (
                <DemandPanel
                  value={scenario.demand}
                  crossSection={scenario.crossSection}
                  seed={scenario.seed}
                  disabled={isBaseline}
                  onChange={updateDemand}
                />
              )}
              {panelTab === 'standards' && <StandardsPanel />}
            </div>
          </aside>
        </div>

        <MetricsPanel scenario={scenario} timeSeconds={timeSeconds} isBaseline={isBaseline} />

        <footer className="workspace-footer">
          <span><Icon name="info" size={14} /> Browser scaffold only — no live simulation, persistence, or standards determination.</span>
          <span>Mock data · reproducible build</span>
        </footer>
      </main>
    </div>
  );
}
