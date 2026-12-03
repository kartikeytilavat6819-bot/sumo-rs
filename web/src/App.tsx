import { useEffect, useMemo, useRef, useState, type ChangeEvent } from 'react';
import { baselineScenario, freshExperiment } from './data/scenarioFixtures';
import { BRIDGE_URL, useBridge, type ConnectionStatus } from './lib/bridge';
import { standardsEndpoint, useStandards } from './lib/standards';
import { formatClock } from './lib/format';
import { rbcFromPlan, scenarioPlans } from './lib/signalPlan';
import type { ScenarioSource } from './lib/location';
import { captureBaseline, deriveResults, type ResultsDocument } from './lib/results';
import {
  RunRequestError,
  buildScenario,
  designFromScenario,
  fetchActiveScenario,
  parseScenarioDocument,
  requestRun,
  runButtonEnabled,
  runButtonLabel,
  runPhase,
  runProgress,
  sameDesign,
  type Design,
  type RequestState,
  type RunRecord,
  type ScenarioDocument,
} from './lib/runLoop';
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
import { EnginePanel, type PedestrianScene, type RbcSetup, type VapSetup } from './components/EnginePanel';
import { LocationPanel, ScenarioSourceLine } from './components/LocationPanel';
import { Icon, type IconName } from './components/Icon';
import { MetricsPanel } from './components/MetricsPanel';
import { ResultsStrip } from './components/ResultsStrip';
import { StandardsPanel } from './components/StandardsPanel';
import { ThreeScene, type CameraView } from './components/ThreeScene';

type PanelTab = 'geometry' | 'demand' | 'standards' | 'location' | 'engines';

const NAV_ITEMS: { id: PanelTab; label: string; icon: IconName }[] = [
  { id: 'geometry', label: 'Cross-section', icon: 'road' },
  { id: 'demand', label: 'Demand', icon: 'layers' },
  { id: 'standards', label: 'Standards', icon: 'shield' },
  { id: 'location', label: 'Location', icon: 'top' },
  { id: 'engines', label: 'Engines', icon: 'play' },
];

// Engine panel setups: the request fixtures from docs/engine-api.md (engine_api.rs tests).
// RBC uses these only when the scenario has no usable signal plan.
// shortcut: VAP and pedestrians are always these fixtures, the scenario carries no .vap/.pua or
// pedestrian scene; upgrade when it does.
const ENGINE_VAP: VapSetup = {
  vapSource:
    'PROGRAM p; ia := Interstage_active(1, 2); IF Stage_active(1) AND (Stage_duration(1) >= 2) THEN Interstage(1, 2) END.',
  puaSource:
    '$SIGNAL_GROUPS\n$\n K1 1\n K2 2\n$STAGES\n$\nstage_1 K1\nred K2\nstage_2 K2\nred K1\n$STARTING_STAGE\n$\nstage_1\n$INTERSTAGE ----\nlength [s]  : 3\nfrom stage : 1\nto stage : 2\n$- - -\n K1 -127 0\n K2 3 127\n$END\n',
  config: {
    timings: {
      '1': { amber: 2.0, red_amber: 0.0, min_green: 0.0, min_red: 0.0 },
      '2': { amber: 0.0, red_amber: 1.0, min_green: 0.0, min_red: 0.0 },
    },
    detectors: [],
  },
  readVars: ['IA'],
};

const ENGINE_RBC: RbcSetup = {
  phases: [
    { sg_id: 1, ring: 0, barrier_group: 0, min_green: 50, passage: 20, max_green: 200, yellow: 30, red_clearance: 20, recall: true },
    { sg_id: 2, ring: 0, barrier_group: 0, min_green: 50, passage: 20, max_green: 200, yellow: 30, red_clearance: 20, recall: false },
  ],
  dt: 10,
};

const ENGINE_PEDESTRIANS: PedestrianScene = {
  population: {
    grid: { origin: [-10.0, -10.0], cell_size: [2.0, 2.0], nx: 10, ny: 10 },
    agents: [
      { id: 7, pos: [0.0, 0.0], cell: [0, 0], desired_speed: 1.34, parameters: 0, value_0x30: 0.0, group_0x70: 0, flag_0x108: false, ctor_scale: 1.0, kind: 0 },
    ],
  },
  motion: [{ vel: [0.0, 0.0], goal: [10.0, 0.0] }],
  params: [{ ap: 2.0, bp: 0.3, as_: 10.0, bs: 0.2, lambda: 0.5 }],
  walls: [],
  config: { dt: 0.1, tau: 0.5, radius: 0.2, cutoff_distance: 3.0, max_speed_factor: 1.3, goal_radius: 0.1 },
};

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

/** A preserved baseline: frozen results plus the design revision they came from. */
interface BaselineRecord {
  results: ResultsDocument;
  revision: number | null;
  design: Design | null;
}

function downloadJson(filename: string, value: unknown): void {
  const url = URL.createObjectURL(new Blob([`${JSON.stringify(value, null, 2)}\n`], { type: 'application/json' }));
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  link.click();
  URL.revokeObjectURL(url);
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
  // Standards describe the bridge's active scenario; a run makes the edited revision active.
  const standards = useStandards(standardsEndpoint(BRIDGE_URL));
  const frames = bridge.frames;
  const firstMs = firstTimeMs(frames);
  const lastMs = lastTimeMs(frames);
  // Clamped at read time, not in an effect: an effect here re-ran on every streamed
  // step and burned through React's nested-update budget during a live run.
  const playhead = Math.min(Math.max(playheadMs, firstMs), lastMs);
  const isBaseline = scenarioKind === 'baseline';

  // The loaded scenario document: its revision is the read-only baseline design.
  const [baseDoc, setBaseDoc] = useState<ScenarioDocument | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  // Highest revision handed out so far; every edited run gets the next one.
  const [topRevision, setTopRevision] = useState(0);
  const [lastRun, setLastRun] = useState<RunRecord | null>(null);
  const [request, setRequest] = useState<RequestState>({ state: 'idle' });
  const [buildNotes, setBuildNotes] = useState<string[]>([]);
  // Where the loaded scenario came from, when it was picked on the map.
  const [locationSource, setLocationSource] = useState<ScenarioSource | null>(null);
  /** True for a study area built from OSM, even after a reload lost the source record. */
  const osmStudy = locationSource !== null || (baseDoc?.id.startsWith('osm-') ?? false);
  const sidewalkM = baselineScenario.crossSection.sidewalkWidthM;
  const baselineDesign = baseDoc ? designFromScenario(baseDoc, sidewalkM) : null;
  const baselinePreset: ScenarioPreset = baselineDesign
    ? { ...baselineScenario, name: baseDoc?.name ?? baselineScenario.name, ...baselineDesign }
    : baselineScenario;
  const scenario = isBaseline ? baselinePreset : experiment;
  const experimentDesign: Design = {
    crossSection: experiment.crossSection,
    approaches: experiment.approaches,
    demand: experiment.demand,
  };
  const isBaselineDesign = baselineDesign !== null && sameDesign(experimentDesign, baselineDesign);
  const edited = lastRun !== null && !sameDesign(experimentDesign, lastRun.design);
  const phase = runPhase(baseDoc !== null, request, lastRun, edited, bridge.run);
  // Status frames arrive when a run starts or ends; between them the recorded steps carry its position.
  const liveRun =
    bridge.run !== null && frames.length > 0
      ? { ...bridge.run, simTimeMs: Math.max(bridge.run.simTimeMs, lastMs) }
      : bridge.run;
  const progress = runProgress(liveRun);

  const adoptScenario = (doc: ScenarioDocument, scenarioHash: string | null, active: boolean) => {
    const design = designFromScenario(doc, sidewalkM);
    setBaseDoc(doc);
    setTopRevision(doc.revision);
    setExperiment((current) => ({ ...current, name: doc.name, ...design }));
    // The bridge's own run (started with --scenario) is this design, still paused.
    setLastRun(active ? { revision: doc.revision, design, scenarioHash, requested: false } : null);
    setRequest({ state: 'idle' });
    setBuildNotes([]);
    setLoadError(null);
    setLocationSource(null);
  };

  useEffect(() => {
    let cancelled = false;
    fetchActiveScenario(bridge.endpoint).then(
      (active) => {
        if (!cancelled) adoptScenario(active.scenario, active.scenarioHash, true);
      },
      (error: unknown) => {
        if (!cancelled) setLoadError(error instanceof Error ? error.message : String(error));
      },
    );
    return () => {
      cancelled = true;
    };
    // Adopt once per bridge endpoint; a loaded file is not overwritten on re-render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [bridge.endpoint]);

  /** The document the current design would run as: the baseline itself, or its next revision. */
  const designDocument = (): { doc: ScenarioDocument; notes: string[] } | null => {
    if (baseDoc === null) return null;
    if (isBaselineDesign) return { doc: baseDoc, notes: [] };
    const built = buildScenario(baseDoc, experimentDesign, topRevision + 1);
    return { doc: built.document, notes: built.notes };
  };

  const startRun = async () => {
    const next = designDocument();
    if (next === null) return;
    const design = experimentDesign;
    setBuildNotes(next.notes);
    setRequest({ state: 'building' });
    try {
      const accepted = await requestRun(bridge.endpoint, next.doc);
      setTopRevision((current) => Math.max(current, next.doc.revision));
      setLastRun({ revision: next.doc.revision, design, scenarioHash: accepted.scenarioHash, requested: true });
      setRequest({ state: 'idle' });
      setScenarioKind('experiment');
      setPlaying(true);
      standards.reload();
    } catch (error) {
      setRequest({
        state: 'failed',
        error: error instanceof RunRequestError ? error : new RunRequestError('run_failed', String(error)),
      });
    }
  };

  const saveScenario = () => {
    const next = designDocument();
    if (next !== null) downloadJson(`${next.doc.id}-rev${next.doc.revision}.json`, next.doc);
  };

  const loadScenarioFile = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = '';
    if (!file) return;
    let parsed: unknown;
    try {
      parsed = JSON.parse(await file.text());
    } catch {
      setLoadError(`${file.name} is not valid JSON`);
      return;
    }
    try {
      adoptScenario(parseScenarioDocument(parsed), null, false);
      // A baseline from another scenario is not comparable with this one.
      setBaseline(null);
    } catch (error) {
      const issues = error instanceof RunRequestError ? error.issues : [];
      setLoadError(
        `${file.name}: ${issues.length ? issues.map((issue) => `${issue.path}: ${issue.message}`).join('; ') : String(error)}`,
      );
    }
  };
  const loadLocation = (doc: ScenarioDocument, source: ScenarioSource) => {
    adoptScenario(doc, null, false);
    setLocationSource(source);
    // A baseline from another intersection is not comparable with this one.
    setBaseline(null);
    setScenarioKind('experiment');
  };

  const frame = useMemo(() => frameAt(frames, playhead), [frames, playhead]);
  const lights = frame?.trafficLights ?? [];
  const activeSignalId = lights.find((light) => light.id === signalId)?.id ?? lights[0]?.id ?? '';
  const signal = signalSummary(lights, activeSignalId);
  // The selected light's plan (netconvert names a tl after its node), else the first one.
  const plans = scenarioPlans(baseDoc?.signals);
  const plan = plans.find((entry) => entry.node_id === activeSignalId) ?? plans[0];
  const engineRbc = (plan ? rbcFromPlan(plan) : null) ?? ENGINE_RBC;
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
  const [baselineRecord, setBaseline] = useState<BaselineRecord | null>(null);
  const baseline = baselineRecord?.results ?? null;
  const stale = results !== null && edited;
  const freezeBlockedReason = stale ? 'Run the edited design before freezing it.' : null;
  const captureBaselineFromRun = () => {
    if (results === null || freezeBlockedReason !== null) return;
    setBaseline({ results: captureBaseline(results), revision: lastRun?.revision ?? null, design: lastRun?.design ?? null });
  };
  const shownResults = isBaseline ? baseline : results;
  const sameDemand =
    baselineRecord?.design && lastRun
      ? baselineRecord.design.demand.passengerVehiclesPerHour === lastRun.design.demand.passengerVehiclesPerHour &&
        baselineRecord.design.demand.busesPerHour === lastRun.design.demand.busesPerHour
      : null;
  const runIssues = request.state === 'failed' ? request.error.issues : [];
  const runError =
    request.state === 'failed'
      ? `${request.error.code}: ${request.error.message}`
      : phase === 'failed'
        ? (bridge.run?.error ?? 'the simulation stopped with an error')
        : null;
  const runStateText = (() => {
    const rev = lastRun ? `rev ${lastRun.revision}` : '';
    switch (phase) {
      case 'no-scenario':
        return loadError
          ? `Runs need a scenario: ${loadError}`
          : 'Loading the scenario from the simulation… or load a scenario file.';
      case 'ready':
        if (lastRun === null) return 'Scenario loaded; not simulated yet.';
        if (!edited && !lastRun.requested) return `Design ${rev} is loaded and not simulated yet.`;
        return `Design edited after ${rev}; results are stale until you run it (as rev ${isBaselineDesign ? baseDoc?.revision : topRevision + 1}).`;
      case 'building':
        return 'Building the network from the design…';
      case 'starting':
        return `Starting the simulation of ${rev}…`;
      case 'running':
        return `Simulating ${rev}: ${formatClock((bridge.run?.simTimeMs ?? 0) / 1000)} of ${formatClock((bridge.run?.endTimeMs ?? 0) / 1000)}`;
      case 'current':
        return `Results current · ${rev} · run finished`;
      case 'failed':
        return `Run failed: ${runError}`;
    }
  })();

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

  // Reset reopens the baseline design; the next run of it gets no new revision.
  const resetToBaseline = () => {
    setExperiment(baseDoc ? { ...freshExperiment(), ...baselinePreset } : freshExperiment());
  };

  const togglePlayback = () => {
    if (!hasTimeline) return;
    if (!playing && playhead >= lastMs) setPlayheadMs(firstMs);
    setPlaying((current) => !current);
  };

  const step = (direction: 1 | -1) => {
    setPlaying(false);
    setPlayheadMs(() => (direction > 0 ? nextStepMs(frames, playhead) : previousStepMs(frames, playhead)));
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
          <span>{osmStudy ? 'OpenStreetMap study' : 'Massachusetts pilot'}</span>
          <span className="workspace-subtitle">{osmStudy ? 'OpenStreetMap intersection study' : 'Signalized intersection study'}</span>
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
            <span><strong>Baseline</strong><small>{baselineRecord ? `Frozen · rev ${baselineRecord.revision ?? '?'}` : 'Not captured'}</small></span>
            <span className="scenario-radio" />
          </button>
          <button
            type="button"
            className={`scenario-button ${!isBaseline ? 'active' : ''}`}
            onClick={() => selectScenario('experiment')}
            aria-pressed={!isBaseline}
          >
            <span className="scenario-icon experiment"><Icon name="layers" size={17} /></span>
            <span><strong>Experiment</strong><small>{edited ? 'Edited · not run' : lastRun?.requested ? `Ran rev ${lastRun.revision}` : 'Editable'}</small></span>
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
            <div className="breadcrumb">Projects <span>/</span> {osmStudy ? 'OpenStreetMap study' : 'Massachusetts pilot'}</div>
            <h1>{scenario.name}</h1>
            <p>
              {locationSource ? `${locationSource.lat.toFixed(5)}, ${locationSource.lon.toFixed(5)}` : osmStudy ? 'OpenStreetMap data (ODbL)' : scenario.location} <span>·</span> {frames.length} recorded steps <span>·</span> playhead{' '}
              {formatClock(playhead / 1000)}
            </p>
          </div>
          <div className="page-actions">
            <label className="button secondary">
              <Icon name="arrow" size={16} /> Load scenario
              <input type="file" accept=".json,application/json" className="sr-only" onChange={loadScenarioFile} />
            </label>
            <button type="button" className="button secondary" onClick={saveScenario} disabled={baseDoc === null}>
              Save scenario
            </button>
            {!isBaseline && (
              <button
                type="button"
                className="button secondary"
                onClick={resetToBaseline}
                disabled={baseDoc === null || isBaselineDesign}
              >
                <Icon name="reset" size={16} /> Reset to baseline
              </button>
            )}
            <button
              type="button"
              className="button primary"
              onClick={startRun}
              disabled={!runButtonEnabled(phase)}
              aria-describedby="run-state"
            >
              <Icon name={phase === 'current' ? 'check' : 'play'} size={16} />
              {runButtonLabel(phase, progress, isBaselineDesign)}
            </button>
            <span className={`scenario-pill ${isBaseline ? 'baseline' : 'experiment'}`}>
              {isBaseline ? 'Showing: Baseline · read-only' : 'Showing: Experiment'}
            </span>
          </div>
        </div>

        {shownResults !== null && (
          <ResultsStrip
            results={shownResults}
            baseline={baseline}
            isBaselineView={isBaseline}
            stale={stale}
            sameDemand={sameDemand}
          />
        )}

        <div className="run-state">
          <p id="run-state" className="fine-print" role="status" aria-live="polite">
            {runStateText}
          </p>
          {(phase === 'running' || phase === 'starting') && (
            <progress max={1} value={progress ?? 0} aria-label="Run progress" />
          )}
          {locationSource && baseDoc && <ScenarioSourceLine name={baseDoc.name} source={locationSource} />}
          {runIssues.length > 0 && (
            <ul className="notice" aria-label="Rejected scenario fields">
              {runIssues.map((issue) => (
                <li key={`${issue.path}:${issue.message}`}>
                  <code>{issue.path || '(document)'}</code>: {issue.message}
                </li>
              ))}
            </ul>
          )}
          {buildNotes.map((note) => (
            <p className="fine-print" key={note}>
              <Icon name="info" size={14} /> {note}
            </p>
          ))}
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
              playheadMs={playhead}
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
              <span className="playback-time">{formatClock(playhead / 1000)}</span>
              <input
                className="timeline"
                type="range"
                min={firstMs}
                max={lastMs}
                step="1"
                value={playhead}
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
                <CrossSectionPanel
                  value={scenario.crossSection}
                  disabled={isBaseline}
                  onChange={updateCrossSection}
                  edges={baseDoc?.road.edges}
                  overrides={experiment.approaches}
                  onChangeOverrides={(approaches) => setExperiment((current) => ({ ...current, approaches }))}
                />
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
              {panelTab === 'location' && <LocationPanel bridgeUrl={bridge.endpoint} onLoad={loadLocation} />}
              {panelTab === 'engines' && (
                <EnginePanel bridgeUrl={bridge.endpoint} vap={ENGINE_VAP} rbc={engineRbc} pedestrians={ENGINE_PEDESTRIANS} />
              )}
            </div>
          </aside>
        </div>

        <MetricsPanel
          results={shownResults}
          baseline={baseline}
          isBaselineView={isBaseline}
          onCaptureBaseline={captureBaselineFromRun}
          resultsRevision={lastRun?.revision ?? null}
          baselineRevision={baselineRecord?.revision ?? null}
          stale={stale}
          freezeBlockedReason={freezeBlockedReason}
          sameDemand={sameDemand}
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
