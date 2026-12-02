/**
 * Control panel for the VISSIM-port engines (`/vap`, `/rbc`, `/pedestrians`). The routes are
 * stateless (docs/ui-engine-contract.md §1), so start/stop/reset live here: VAP and RBC resend
 * their whole input history each tick, pedestrians send their current state. Wire shapes follow
 * docs/engine-api.md; they are not final, so every request and reply type sits in this file.
 */
import { useCallback, useEffect, useRef, useState } from 'react';
import { bridgeHttpUrl } from '../lib/runLoop';
import { Icon } from './Icon';

// ---------- wire types: /vap ----------

export const SIGNAL_DISPLAYS = [
  'Amber', 'AmberFlashing', 'GreenAmber', 'Green', 'GreenFlashing', 'RedGreenFlashing',
  'Red', 'RedFlashing', 'RedAmber', 'OffRed', 'Off',
] as const;
export type SignalDisplay = (typeof SIGNAL_DISPLAYS)[number];

export interface SgTiming { amber: number; red_amber: number; min_green: number; min_red: number }
export interface DetectorInput {
  front_ends: number;
  rear_ends: number;
  occupancy: number;
  headway: number;
  occup_rate: number;
  velocity: number;
  veh_length: number;
}
export interface VapConfig { timings: Record<string, SgTiming>; detectors: number[] }
export interface VapStepRequest { detectors: Record<string, DetectorInput>; read_vars: string[] }
export interface VapRunRequest { vap_source: string; pua_source: string; config: VapConfig; steps: VapStepRequest[] }
export interface VapStepResponse { time: number; displays: Record<string, SignalDisplay>; vars: Record<string, number> }
export interface VapRunResponse { program: string; steps: VapStepResponse[] }

// ---------- wire types: /rbc (times in tenths of a second) ----------

export interface PhaseConfig {
  sg_id: number;
  ring: number;
  barrier_group: number;
  min_green: number;
  passage: number;
  max_green: number;
  yellow: number;
  red_clearance: number;
  recall: boolean;
}
export interface RbcStepRequest { dt: number; actuated: number[] }
export interface RbcRunRequest { phases: PhaseConfig[]; steps: RbcStepRequest[] }
export const RBC_INTERVALS = ['Green', 'Yellow', 'RedClearance', 'Red'] as const;
export type RbcInterval = (typeof RBC_INTERVALS)[number];
export interface SignalGroupOutput { sg_id: number; interval: RbcInterval; color: number; vissim_state: number; rbc_state: number }
export interface RbcStepResponse { time: number; outputs: SignalGroupOutput[] }

// ---------- wire types: /pedestrians ----------

export type Vec2 = [number, number];
export interface GridSpec { origin: Vec2; cell_size: Vec2; nx: number; ny: number }
export interface PedAgent {
  id: number;
  pos: Vec2;
  cell: [number, number];
  desired_speed: number;
  parameters: number;
  value_0x30: number;
  group_0x70: number;
  flag_0x108: boolean;
  ctor_scale: number;
  kind: number;
}
export interface PedMotion { vel: Vec2; goal: Vec2 }
export interface SocialForceParams { ap: number; bp: number; as_: number; bs: number; lambda: number }
export interface Wall { a: Vec2; b: Vec2 }
export interface PedStepConfig {
  dt: number;
  tau: number;
  radius: number;
  cutoff_distance: number;
  max_speed_factor: number;
  goal_radius: number;
}
export interface PedestrianStepRequest { params: SocialForceParams[]; walls: Wall[]; config: PedStepConfig; steps: number }
export interface PedestrianRunRequest {
  population: { grid: GridSpec; agents: PedAgent[] };
  motion: PedMotion[];
  request: PedestrianStepRequest;
}
export interface PedAgentState { id: number; pos: Vec2; vel: Vec2; cell: [number, number] }
export interface PedestrianStepResponse { agents: PedAgentState[] }

/** The pedestrian scene as the UI owns it: the initial snapshot that Reset restores. */
export interface PedestrianScene {
  population: PedestrianRunRequest['population'];
  motion: PedMotion[];
  params: SocialForceParams[];
  walls: Wall[];
  config: PedStepConfig;
}

// ---------- transport and errors ----------

/** `code` is the bridge's error code, or a UI code: bridge_offline, bridge_mismatch, bad_response, desync, history_limit. */
export class EngineError extends Error {
  readonly status: number | null;
  readonly code: string;

  constructor(status: number | null, code: string, message: string) {
    super(message);
    this.name = 'EngineError';
    this.status = status;
    this.code = code;
  }
}

const OFFLINE_CODES = new Set(['engine_unavailable', 'bridge_offline', 'bridge_mismatch']);
const RETRYABLE_CODES = new Set(['engine_failed', 'engine_timeout', 'engine_unavailable', 'bridge_offline']);
const STEP_BLOCKING_CODES = new Set([...OFFLINE_CODES, 'desync', 'history_limit']);
/** Contract §6.3: stop Play once a reply takes this long or the history gets this long. */
const SLOW_REPLY_MS = 5000;
const MAX_HISTORY = 36000;

type Json = Record<string, unknown>;
const isRecord = (value: unknown): value is Json => typeof value === 'object' && value !== null && !Array.isArray(value);
const isNumber = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value);
const isInt = (value: unknown): value is number => Number.isInteger(value);
const isString = (value: unknown): value is string => typeof value === 'string';
const isPair = (value: unknown): value is Vec2 => Array.isArray(value) && value.length === 2 && value.every(isNumber);
const isIntPair = (value: unknown): value is [number, number] => isPair(value) && value.every(isInt);

const bad = (path: string) => new EngineError(200, 'bad_response', `POST ${path} reply had an unexpected shape`);

async function postEngine(bridgeUrl: string, path: string, payload: unknown, fetchImpl: typeof fetch): Promise<unknown> {
  const url = bridgeHttpUrl(bridgeUrl, path);
  let response: Response;
  try {
    response = await fetchImpl(url, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
      body: JSON.stringify(payload),
    });
  } catch {
    throw new EngineError(null, 'bridge_offline', `Bridge not reachable at ${bridgeHttpUrl(bridgeUrl, '')}`);
  }
  let body: unknown;
  try {
    body = await response.json();
  } catch {
    throw response.ok
      ? new EngineError(response.status, 'bad_response', `POST ${path} answered without JSON`)
      : new EngineError(response.status, 'bridge_mismatch', `POST ${path} answered ${response.status}: the bridge has no engine routes`);
  }
  if (!response.ok) {
    const error = isRecord(body) && isRecord(body.error) ? body.error : null;
    const code = isString(error?.code) ? error.code : 'bad_response';
    if (code === 'bad_json' || code === 'bad_request') console.error(`POST ${path} was rejected as ${code}`, payload);
    throw new EngineError(response.status, code, isString(error?.message) ? error.message : `POST ${path} answered ${response.status}`);
  }
  return body;
}

function parseVapResponse(body: unknown): VapRunResponse {
  if (!isRecord(body) || !isString(body.program) || !Array.isArray(body.steps)) throw bad('/vap');
  const steps = body.steps.map((step): VapStepResponse => {
    if (!isRecord(step) || !isNumber(step.time) || !isRecord(step.displays) || !isRecord(step.vars)) throw bad('/vap');
    const displays: Record<string, SignalDisplay> = {};
    for (const [sg, display] of Object.entries(step.displays)) {
      const known = SIGNAL_DISPLAYS.find((name) => name === display);
      if (known === undefined) throw bad('/vap');
      displays[sg] = known;
    }
    const vars: Record<string, number> = {};
    for (const [name, value] of Object.entries(step.vars)) {
      if (!isNumber(value)) throw bad('/vap');
      vars[name] = value;
    }
    return { time: step.time, displays, vars };
  });
  return { program: body.program, steps };
}

function parseRbcResponse(body: unknown): RbcStepResponse[] {
  if (!Array.isArray(body)) throw bad('/rbc');
  return body.map((step): RbcStepResponse => {
    if (!isRecord(step) || !isInt(step.time) || !Array.isArray(step.outputs)) throw bad('/rbc');
    const outputs = step.outputs.map((out): SignalGroupOutput => {
      const interval = isRecord(out) ? RBC_INTERVALS.find((name) => name === out.interval) : undefined;
      if (!isRecord(out) || interval === undefined || !isInt(out.sg_id) || !isInt(out.color) || !isInt(out.vissim_state) || !isInt(out.rbc_state)) {
        throw bad('/rbc');
      }
      return { sg_id: out.sg_id, interval, color: out.color, vissim_state: out.vissim_state, rbc_state: out.rbc_state };
    });
    return { time: step.time, outputs };
  });
}

function parsePedResponse(body: unknown, sent: PedAgent[]): PedestrianStepResponse {
  if (!isRecord(body) || !Array.isArray(body.agents) || body.agents.length !== sent.length) throw bad('/pedestrians');
  const agents = body.agents.map((agent, i): PedAgentState => {
    if (!isRecord(agent) || agent.id !== sent[i].id || !isPair(agent.pos) || !isPair(agent.vel) || !isIntPair(agent.cell)) {
      throw bad('/pedestrians');
    }
    return { id: sent[i].id, pos: agent.pos, vel: agent.vel, cell: agent.cell };
  });
  return { agents };
}

/** Prefix check (contract §3): replies for steps already shown must not change. */
function checkPrefix<T>(shown: T[], reply: T[]): void {
  if (JSON.stringify(reply.slice(0, shown.length)) !== JSON.stringify(shown)) {
    throw new EngineError(null, 'desync', 'The engine replayed the input history differently. Reset to continue.');
  }
}

function checkHistoryLimit(steps: number, startedAt: number): void {
  if (steps > MAX_HISTORY || performance.now() - startedAt > SLOW_REPLY_MS) {
    throw new EngineError(null, 'history_limit', 'history limit reached, reset to continue');
  }
}

// ---------- shared stepping loop ----------

/**
 * One request in flight at most; while playing, a tick fires `intervalMs` after the previous one
 * started, or at once if the reply came back late (missed ticks are dropped, contract §6.1).
 */
function useStepper(stepOnce: () => Promise<void>, intervalMs: number) {
  const [playing, setPlaying] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<EngineError | null>(null);
  const stepRef = useRef(stepOnce);
  stepRef.current = stepOnce;
  const lastStart = useRef(0);

  const run = useCallback(async () => {
    lastStart.current = performance.now();
    setBusy(true);
    try {
      await stepRef.current();
      setError(null);
    } catch (caught) {
      setError(caught instanceof EngineError ? caught : new EngineError(null, 'bad_response', String(caught)));
      setPlaying(false);
    } finally {
      setBusy(false);
    }
  }, []);

  const blocked = error !== null && STEP_BLOCKING_CODES.has(error.code);
  useEffect(() => {
    if (!playing || busy || blocked) return;
    const id = window.setTimeout(run, Math.max(0, lastStart.current + intervalMs - performance.now()));
    return () => window.clearTimeout(id);
  }, [playing, busy, blocked, intervalMs, run]);

  /** Reset clears `error` but not `offline` (contract §8). */
  const clearError = () => setError((current) => (current !== null && OFFLINE_CODES.has(current.code) ? current : null));
  return { playing, setPlaying, busy, error, blocked, run, clearError };
}

type Stepper = ReturnType<typeof useStepper>;

function errorText(error: EngineError): string {
  if (error.code === 'bad_json' || error.code === 'bad_request') return 'internal request error';
  return error.message;
}

function ErrorBanner({ stepper }: { stepper: Stepper }) {
  const { error } = stepper;
  if (error === null) return null;
  return (
    <div className="notice" role="alert">
      <Icon name="info" size={14} />
      <p className="fine-print">
        <span className="status-badge status-error">{error.status === null ? error.code : `${error.status} ${error.code}`}</span>{' '}
        {errorText(error)}
        {error.code === 'engine_failed' && ' Try Reset.'}
        {error.code === 'engine_timeout' && ' Try Reset to shorten the history.'}
      </p>
      {RETRYABLE_CODES.has(error.code) && (
        <button type="button" className="button secondary" disabled={stepper.busy} onClick={stepper.run}>
          <Icon name="reset" size={14} /> Retry
        </button>
      )}
    </div>
  );
}

function Controls({ stepper, onReset, label }: { stepper: Stepper; onReset: () => void; label: string }) {
  const { playing, busy, blocked } = stepper;
  return (
    <div className="metrics-actions" aria-label={`${label} controls`}>
      {playing ? (
        <button type="button" className="button secondary" onClick={() => stepper.setPlaying(false)}>
          <Icon name="pause" size={14} /> Stop
        </button>
      ) : (
        <button type="button" className="button" disabled={busy || blocked} onClick={() => stepper.setPlaying(true)}>
          <Icon name="play" size={14} /> Start
        </button>
      )}
      <button type="button" className="button secondary" disabled={busy || playing || blocked} onClick={stepper.run}>
        Step
      </button>
      <button type="button" className="button secondary" disabled={busy} onClick={onReset}>
        <Icon name="reset" size={14} /> Reset
      </button>
      {busy && <span className="status-badge status-pending">Waiting for engine…</span>}
    </div>
  );
}

const DISPLAY_CLASS: Record<SignalDisplay, string> = {
  Green: 'signal-green', GreenFlashing: 'signal-green',
  Amber: 'signal-amber', AmberFlashing: 'signal-amber', GreenAmber: 'signal-amber', RedAmber: 'signal-amber',
  Red: 'signal-red', RedFlashing: 'signal-red', RedGreenFlashing: 'signal-red', OffRed: 'signal-red',
  Off: '',
};
const INTERVAL_CLASS: Record<RbcInterval, string> = { Green: 'signal-green', Yellow: 'signal-amber', RedClearance: 'signal-red', Red: 'signal-red' };

function SignalChip({ label, state, className }: { label: string; state: string; className: string }) {
  return (
    <span className="signal-status">
      <i className={className} aria-hidden="true" /> {label}: {state}
    </span>
  );
}

// ---------- VAP ----------

export interface VapSetup { vapSource: string; puaSource: string; config: VapConfig; readVars: string[] }

function VapSection({ setup, bridgeUrl, fetchImpl }: { setup: VapSetup; bridgeUrl: string; fetchImpl: typeof fetch }) {
  const [programId, setProgramId] = useState('');
  const [program, setProgram] = useState<string | null>(null);
  const [history, setHistory] = useState<VapStepRequest[]>([]);
  const [results, setResults] = useState<VapStepResponse[]>([]);
  const stepS = results[0]?.time ?? 1; // one step is 1 / VAP_Frequency s, learnt from the first reply

  const stepper = useStepper(async () => {
    const next: VapStepRequest = { detectors: {}, read_vars: setup.readVars };
    const steps = [...history, next];
    const request: VapRunRequest = { vap_source: setup.vapSource, pua_source: setup.puaSource, config: setup.config, steps };
    const startedAt = performance.now();
    const reply = parseVapResponse(await postEngine(bridgeUrl, '/vap', request, fetchImpl));
    if (reply.steps.length !== steps.length) throw bad('/vap');
    checkPrefix(results, reply.steps);
    setProgram(reply.program);
    setHistory(steps);
    setResults(reply.steps);
    checkHistoryLimit(steps.length, startedAt);
  }, stepS * 1000);

  const reset = () => {
    stepper.setPlaying(false);
    stepper.clearError();
    setHistory([]);
    setResults([]);
  };
  const setupKey = JSON.stringify(setup);
  useEffect(reset, [setupKey]); // edited configuration makes shown results stale: Reset is the default (§8)

  const last = results.at(-1);
  const mismatch = program !== null && programId.trim() !== '' && program !== programId.trim();
  return (
    <section className="panel-stack" aria-label="VAP controller">
      <div className="panel-intro">
        <span className="eyebrow">/vap</span>
        <h2>VAP controller{program !== null && ` · ${program}`}</h2>
      </div>
      <label className="field">
        <span className="field-heading">Program id</span>
        <input type="text" value={programId} placeholder="PROGRAM name in the .vap file" onChange={(e) => setProgramId(e.target.value)} />
      </label>
      {mismatch && <p className="fine-print"><span className="status-badge status-warn">Program mismatch</span> The engine ran “{program}”.</p>}
      <Controls stepper={stepper} onReset={reset} label="VAP" />
      <ErrorBanner stepper={stepper} />
      <p className="fine-print" role="status">t = {last ? last.time : 0} s · step {results.length}</p>
      {last && (
        <div className="metrics-actions" aria-label="Signal groups">
          {Object.entries(last.displays).map(([sg, display]) => (
            <SignalChip key={sg} label={`SG ${sg}`} state={display} className={DISPLAY_CLASS[display]} />
          ))}
        </div>
      )}
      {last && Object.keys(last.vars).length > 0 && (
        <p className="fine-print">{Object.entries(last.vars).map(([name, value]) => `${name} = ${value}`).join(' · ')}</p>
      )}
    </section>
  );
}

// ---------- RBC ----------

/** `label` names where the phases came from (a scenario plan); none means the demo fixture. */
export interface RbcSetup { phases: PhaseConfig[]; dt: number; label?: string }

function RbcSection({ setup, bridgeUrl, fetchImpl }: { setup: RbcSetup; bridgeUrl: string; fetchImpl: typeof fetch }) {
  const [history, setHistory] = useState<RbcStepRequest[]>([]);
  const [results, setResults] = useState<RbcStepResponse[]>([]);

  const stepper = useStepper(async () => {
    const steps: RbcStepRequest[] = [...history, { dt: setup.dt, actuated: [] }];
    const request: RbcRunRequest = { phases: setup.phases, steps };
    const startedAt = performance.now();
    const reply = parseRbcResponse(await postEngine(bridgeUrl, '/rbc', request, fetchImpl));
    if (reply.length !== steps.length) throw bad('/rbc');
    checkPrefix(results, reply);
    setHistory(steps);
    setResults(reply);
    checkHistoryLimit(steps.length, startedAt);
  }, setup.dt * 100); // dt is in tenths of a second

  const reset = () => {
    stepper.setPlaying(false);
    stepper.clearError();
    setHistory([]);
    setResults([]);
  };
  const setupKey = JSON.stringify(setup);
  useEffect(reset, [setupKey]);

  const last = results.at(-1);
  return (
    <section className="panel-stack" aria-label="RBC controller">
      <div className="panel-intro">
        <span className="eyebrow">/rbc</span>
        <h2>Ring-barrier controller</h2>
        <p className="fine-print">{setup.label ?? 'Demo phases: the scenario has no signal plan'}</p>
      </div>
      <Controls stepper={stepper} onReset={reset} label="RBC" />
      <ErrorBanner stepper={stepper} />
      <p className="fine-print" role="status">t = {last ? last.time / 10 : 0} s · step {results.length}</p>
      <ul className="location-list" aria-label="Phases">
        {setup.phases.map((phase, i) => {
          const out = last?.outputs[i];
          return (
            <li key={phase.sg_id}>
              <span className="location-title">
                {out ? <SignalChip label={`SG ${phase.sg_id}`} state={out.interval} className={INTERVAL_CLASS[out.interval]} /> : `SG ${phase.sg_id}`}
                {phase.recall && <span className="status-badge status-ok">Recall</span>}
              </span>
              <span className="fine-print">
                Ring {phase.ring} · barrier {phase.barrier_group} · green {phase.min_green / 10}–{phase.max_green / 10} s · passage{' '}
                {phase.passage / 10} s · yellow {phase.yellow / 10} s · red clearance {phase.red_clearance / 10} s
              </span>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

// ---------- pedestrians ----------

function PedestrianSection({ scene, bridgeUrl, fetchImpl }: { scene: PedestrianScene; bridgeUrl: string; fetchImpl: typeof fetch }) {
  const [population, setPopulation] = useState(scene.population);
  const [motion, setMotion] = useState(scene.motion);
  const [time, setTime] = useState(0);

  const stepper = useStepper(async () => {
    const request: PedestrianRunRequest = {
      population,
      motion,
      request: { params: scene.params, walls: scene.walls, config: scene.config, steps: 1 },
    };
    const reply = parsePedResponse(await postEngine(bridgeUrl, '/pedestrians', request, fetchImpl), population.agents);
    setPopulation({ ...population, agents: population.agents.map((agent, i) => ({ ...agent, pos: reply.agents[i].pos, cell: reply.agents[i].cell })) });
    setMotion(motion.map((m, i) => ({ ...m, vel: reply.agents[i].vel })));
    setTime((t) => t + scene.config.dt);
  }, scene.config.dt * 1000);

  const reset = () => {
    stepper.setPlaying(false);
    stepper.clearError();
    setPopulation(scene.population);
    setMotion(scene.motion);
    setTime(0);
  };
  const sceneKey = JSON.stringify(scene);
  useEffect(reset, [sceneKey]);

  const speeds = motion.map((m) => Math.sqrt(m.vel[0] * m.vel[0] + m.vel[1] * m.vel[1]));
  const meanSpeed = speeds.length ? speeds.reduce((sum, s) => sum + s, 0) / speeds.length : null;
  return (
    <section className="panel-stack" aria-label="Pedestrians">
      <div className="panel-intro">
        <span className="eyebrow">/pedestrians</span>
        <h2>Pedestrians</h2>
      </div>
      <Controls stepper={stepper} onReset={reset} label="Pedestrian" />
      <ErrorBanner stepper={stepper} />
      <div className="status-grid" role="status">
        <div><span>Agents</span><strong>{population.agents.length}</strong></div>
        <div><span>Mean speed</span><strong>{meanSpeed === null ? '—' : `${meanSpeed.toFixed(2)} m/s`}</strong></div>
        <div><span>Time</span><strong>{time.toFixed(1)} s</strong></div>
      </div>
    </section>
  );
}

// ---------- panel ----------

export interface EnginePanelProps {
  bridgeUrl: string;
  vap: VapSetup;
  rbc: RbcSetup;
  pedestrians: PedestrianScene;
  fetchImpl?: typeof fetch;
}

export function EnginePanel({ bridgeUrl, vap, rbc, pedestrians, fetchImpl = fetch }: EnginePanelProps) {
  return (
    <div className="panel-stack">
      <div className="panel-intro">
        <span className="eyebrow">VISSIM engine</span>
        <h2>Engines</h2>
        <p>Each request replays from t = 0; Reset happens in the browser.</p>
      </div>
      <VapSection setup={vap} bridgeUrl={bridgeUrl} fetchImpl={fetchImpl} />
      <RbcSection setup={rbc} bridgeUrl={bridgeUrl} fetchImpl={fetchImpl} />
      <PedestrianSection scene={pedestrians} bridgeUrl={bridgeUrl} fetchImpl={fetchImpl} />
    </div>
  );
}
