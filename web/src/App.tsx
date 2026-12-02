import { useEffect, useMemo, useRef, useState } from 'react';
import { baselineScenario, freshExperiment } from './data/scenarioFixtures';
import { BRIDGE_URL, useBridge, type ConnectionStatus } from './lib/bridge';
import { standardsEndpoint, useStandards } from './lib/standards';
import { formatClock } from './lib/format';
import { captureBaseline, deriveResults, type ResultsDocument } from './lib/results';
import {
  firstTimeMs,
  frameAt,
  lastTimeMs,
  nextStepMs,
  previousStepMs,
  type SnapshotTrafficLight,
} from './lib/timeline';
import type { CrossSection, DemandSettings, ScenarioKind, ScenarioPreset } from './types';import { CrossSectionPanel } from './components/CrossSectionPanel';
import { DemandPanel } from './components/DemandPanel';
import { Icon, type IconName } from './components/Icon';
import { MetricsPanel } from './components/MetricsPanel';
import { StandardsPanel } from './components/StandardsPanel';
import { ThreeScene, type CameraView } from './components/ThreeScene';

type PanelTab = 'geometry' | 'demand' | 'standards';

const NAV_ITEMS: { id: PanelTab; label: string; icon: IconName }[] = [
  { id: 'geometry', label: 'Cross-section', icon: 'road' },
  { id: 'demand', label: 'Demand', icon: 'layers' },
  { id: 'standards', label: 'Standards', icon: 'shield' },
];

const STATUS_LABEL: Record<ConnectionStatus, string> = {
  connecting: 'Connecting',
  open: 'Connected',
  closed: 'Disconnected',
  error: 'Connection error',
};

const STATUS_CLASS: Record<ConnectionStatus, string> = {
  connecting: 'waiting',
  open: 'online',
  closed: 'offline',
  error: 'error',
};

type SignalSummary = { color: 'green' | 'amber' | 'red'; label: string };

/** Summarise a traffic light from a frame; generic nets have no NS/EW axis ids. */
function signalSummary(lights: SnapshotTrafficLight[], id: string): SignalSummary | null {
  const light = lights.find((entry) => entry.id === id) ?? lights[0];
  if (!light) return null;
  const color = /[Gg]/.test(light.state) ? 'green' : /[yY]/.test(light.state) ? 'amber' : 'red';
  return { color, label: `${light.phaseName || light.id} · ${light.state}` };
}

export function App() {
  const [scenarioKind, setScenarioKind] = useState<ScenarioKind>('experiment');
  const [experiment, setExperiment] = useState<ScenarioPreset>(freshExperiment);
  const [panelTab, setPanelTab] = useState<PanelTab>('geometry');
  const [view, setView] = useState<CameraView>('perspective');
  const [playing, setPlaying] = useState(true);
  const [speed, setSpeed] = useState(1);
  const [playheadMs, setPlayheadMs] = useState(0);
  const [signalId, setSignalId] = useState('');
  const bridge = useBridge(BRIDGE_URL);
  // shortcut: panel edits still live in a preset, not a P10 scenario document, so
  // results describe the bridge's active scenario; POST /standards accepts an edited one.
  const standards = useStandards(standardsEndpoint(BRIDGE_URL));
  const frames = bridge.frames;
  const firstMs = firstTimeMs(frames);
  const lastMs = lastTimeMs(frames);
  const scenario = scenarioKind === 'baseline' ? baselineScenario : experiment;
  const isBaseline = scenarioKind === 'baseline';
  const frame = useMemo(() => frameAt(frames, playheadMs), [frames, playheadMs]);
  const lights = frame?.trafficLights ?? [];
  const activeSignalId = lights.find((light) => light.id === signalId)?.id ?? lights[0]?.id ?? '';
  const signal = signalSummary(lights, activeSignalId);
  const hasTimeline = frames.length > 0;
  const standardsAttention = standards.report
    ? standards.report.counts.error + standards.report.counts.warning + standards.report.counts.exception
    : 0;

  // shortcut: the whole recording is re-scanned on every step (O(frames) per
  // frame, cheap at the 36 000-frame cap); fold incrementally if runs get longer.
  const results = useMemo(
    () =>
      frames.length === 0
        ? null
        : deriveResults(frames, bridge.scene, {
            run: bridge.run
              ? {
                  seed: bridge.run.seed,
                  scenarioHash: bridge.run.scenarioHash,
                  beginMs: bridge.run.beginTimeMs,
                  endMs: bridge.run.endTimeMs,
                  stepMs: bridge.run.stepMs,
                  complete: bridge.run.finished,
                }
              : undefined,
          }),
    [frames, bridge.scene, bridge.run],
  );
  // The baseline is a frozen copy; edits and later runs cannot mutate it.
  const [baseline, setBaseline] = useState<ResultsDocument | null>(null);
  const captureBaselineFromRun = () => {
    if (results !== null) setBaseline(captureBaseline(results));
  };
  const shownResults = isBaseline ? baseline : results;

  useEffect(() => {
    if (!hasTimeline) return;
    setPlayheadMs((current) => Math.min(Math.max(current, firstMs), lastMs));
  }, [firstMs, lastMs, hasTimeline]);

  // Bounds via a ref: depending on them restarted the loop on every streamed step,
  // so the 100 ms accumulator never filled and playback stalled during a live run.
  const boundsRef = useRef({ firstMs, lastMs });
  boundsRef.current = { firstMs, lastMs };
  const canPlay = frames.length >= 2;
  useEffect(() => {
    if (!playing || !canPlay) return;
    let handle = 0;
    let previous = performance.now();
    let accumulator = 0;
    const tick = (now: number) => {
      accumulator += Math.min((now - previous) / 1000, 0.25);
      previous = now;
      if (accumulator >= 0.1) {
        const steps = Math.floor(accumulator / 0.1);
        accumulator -= steps * 0.1;
        const { firstMs: first, lastMs: last } = boundsRef.current;
        setPlayheadMs((current) => Math.min(last, Math.max(first, current) + steps * 100 * speed));
      }
      handle = requestAnimationFrame(tick);
    };
    handle = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(handle);
  }, [playing, canPlay, speed]);

  const selectScenario = (kind: ScenarioKind) => {
    setScenarioKind(kind);
  };

  const resetExperiment = () => {
    setExperiment(freshExperiment());
  };

  const togglePlayback = () => {
    if (!hasTimeline) return;
    if (!playing && playheadMs >= lastMs) setPlayheadMs(firstMs);
    setPlaying((current) => !current);
  };

  const step = (direction: 1 | -1) => {
    setPlaying(false);
    setPlayheadMs((current) =>
      direction > 0 ? nextStepMs(frames, current) : previousStepMs(frames, current),
    );
  };

  const resetPlayback = () => {
    setPlaying(false);
    setPlayheadMs(firstMs);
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
          <span className={`bridge-pill ${STATUS_CLASS[bridge.status]}`}>
            <span /> {STATUS_LABEL[bridge.status]} · {frames.length} steps
          </span>
          <span className="version-label">Snapshot contract v1</span>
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
            <span><strong>Baseline</strong><small>{baseline ? 'Preserved' : 'Not captured'}</small></span>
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
              {item.id === 'standards' && standardsAttention > 0 && (
                <span className="nav-badge">{standardsAttention}</span>
              )}
            </button>
          ))}
        </nav>

        <div className="sidebar-spacer" />
        <div className="engine-status">
          <span className="eyebrow">Simulation bridge</span>
          <div>
            <span className={`status-dot ${STATUS_CLASS[bridge.status]}`} /> {STATUS_LABEL[bridge.status]}
          </div>
          <p>{bridge.error ?? bridge.endpoint}</p>
          <button type="button" className="button secondary" onClick={bridge.reconnect}>
            <Icon name="reset" size={14} /> Reconnect
          </button>
        </div>
        <div className="sidebar-footer">
          <Icon name="info" size={15} />
          <span>Browser playback · contract v1</span>
        </div>
      </aside>

      <main className="main-content" id="workspace">
        <div className="page-heading">
          <div>
            <div className="breadcrumb">Projects <span>/</span> Massachusetts pilot</div>
            <h1>{scenario.name}</h1>
            <p>
              {scenario.location} <span>·</span> {frames.length} recorded steps <span>·</span> playhead{' '}
              {formatClock(playheadMs / 1000)}
            </p>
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
                <span className="eyebrow">
                  {bridge.status === 'open' ? 'Live snapshot stream' : 'Recorded snapshots'}
                </span>
                <h2 id="viewport-heading">Network view</h2>
              </div>
              <span className="signal-status">
                {lights.length > 1 && (
                  <select
                    className="signal-select"
                    aria-label="Traffic light"
                    value={activeSignalId}
                    onChange={(event) => setSignalId(event.target.value)}
                  >
                    {lights.map((light) => (
                      <option key={light.id} value={light.id}>{light.id}</option>
                    ))}
                  </select>
                )}
                {signal ? (
                  <>
                    <span className="signal-pair" aria-label={`Signal state ${signal.label}`}>
                      <i className={`signal-${signal.color}`} />
                    </span>
                    {signal.label}
                  </>
                ) : (
                  'No signal data'
                )}
              </span>
            </div>
            <ThreeScene
              network={bridge.scene}
              frames={frames}
              playheadMs={playheadMs}
              playing={playing}
              speed={speed}
              view={view}
              onViewChange={setView}
              statusLabel={STATUS_LABEL[bridge.status]}
              delay={results?.summary.find((row) => row.metric === 'delay')}
            />
            <div className="playback-bar">
              <button
                type="button"
                className="play-button"
                onClick={togglePlayback}
                disabled={!hasTimeline}
                aria-label={playing ? 'Pause playback' : 'Play recorded steps'}
              >
                <Icon name={playing ? 'pause' : 'play'} size={18} />
              </button>
              <button
                type="button"
                className="icon-button"
                onClick={() => step(-1)}
                disabled={!hasTimeline}
                aria-label="Step back"
                title="Step back"
              >
                <span aria-hidden="true">◀|</span>
              </button>
              <button
                type="button"
                className="icon-button"
                onClick={() => step(1)}
                disabled={!hasTimeline}
                aria-label="Step forward"
                title="Step forward"
              >
                <span aria-hidden="true">|▶</span>
              </button>
              <button
                type="button"
                className="icon-button"
                onClick={resetPlayback}
                disabled={!hasTimeline}
                aria-label="Reset playback"
                title="Reset playback"
              >
                <Icon name="reset" size={17} />
              </button>
              <span className="playback-time">{formatClock(playheadMs / 1000)}</span>
              <input
                className="timeline"
                type="range"
                min={firstMs}
                max={lastMs}
                step="1"
                value={Math.min(Math.max(playheadMs, firstMs), lastMs)}
                disabled={frames.length < 2}
                aria-label="Playback timeline"
                onChange={(event) => {
                  setPlaying(false);
                  setPlayheadMs(Number(event.target.value));
                }}
              />
              <span className="playback-time duration">
                {hasTimeline ? formatClock(lastMs / 1000) : '—'}
              </span>
              <label className="speed-control">
                <span className="sr-only">Playback speed</span>
                <select value={speed} onChange={(event) => setSpeed(Number(event.target.value))}>
                  <option value="0.25">0.25×</option>
                  <option value="0.5">0.5×</option>
                  <option value="1">1×</option>
                  <option value="2">2×</option>
                  <option value="4">4×</option>
                  <option value="8">8×</option>
                </select>
              </label>
            </div>
            {bridge.sceneError && (
              <p className="scene-error-inline" role="alert">
                <Icon name="info" size={14} /> Scene rejected: {bridge.sceneError}
              </p>
            )}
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
                  disabled={isBaseline}
                  onChange={updateDemand}
                />
              )}
              {panelTab === 'standards' && (
                <StandardsPanel
                  report={standards.report}
                  status={standards.status}
                  error={standards.error}
                  onReload={standards.reload}
                />
              )}
            </div>
          </aside>
        </div>

        <MetricsPanel
          results={shownResults}
          baseline={baseline}
          isBaselineView={isBaseline}
          onCaptureBaseline={captureBaselineFromRun}
        />

        <footer className="workspace-footer">
          <span>
            <Icon name="info" size={14} /> Playback of snapshots recorded from the bridge — no re-simulation
            while scrubbing, no compliance determination.
          </span>
          <span>Snapshot contract v1 · reproducible build</span>
        </footer>
      </main>
    </div>
  );
}
