/**
 * WebSocket client for the P11 browser bridge contract (`crates/sumo_api`).
 *
 * Transport framing is not fixed by the Rust crate, so it is fixed here:
 *
 * - A **scene** frame is a JSON text frame
 *   `{"type":"scene","schemaVersion":1,"netXml":"<net>…</net>"}`.
 * - A **step** frame is the bare `Snapshot` object from the contract
 *   (`schemaVersion`, `simTimeMs`, `vehicles[]`, `trafficLights[]`), v2 or the
 *   older v1, which carries no `waitingTimeS`.
 *
 * Frames newer than the versions this client understands are rejected with a
 * message, never silently mangled.
 */
import { useCallback, useEffect, useState } from 'react';
import type { NetworkScene } from './netScene';
import { parseNetXml } from './netScene';
import type { Snapshot } from './timeline';

export const SNAPSHOT_SCHEMA_VERSION = 2;
export const SCENE_SCHEMA_VERSION = 1;
export const STATUS_SCHEMA_VERSION = 1;

/** Default bridge endpoint; override with `VITE_BRIDGE_URL`. */
export const BRIDGE_URL =
  (import.meta.env.VITE_BRIDGE_URL as string | undefined)?.trim() || 'ws://127.0.0.1:8080/ws';

/** Safety cap so a long run cannot exhaust browser memory. */
export const MAX_RECORDED_FRAMES = 36_000;

export class BridgeProtocolError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'BridgeProtocolError';
  }
}

export type BridgeMessage =
  | { kind: 'scene'; netXml: string }
  | { kind: 'snapshot'; snapshot: Snapshot }
  | { kind: 'status'; status: BridgeRunStatus };

/** Run state the sidecar reports; anything else is a protocol error. */
export type RunState = 'loading' | 'running' | 'paused' | 'finished' | 'error';

/** `{"type":"status",...}` frame: run window and identity for the result rows. */
export interface BridgeRunStatus {
  state: RunState;
  /** True when the run ended because it reached `endTimeMs`. */
  finished: boolean;
  simTimeMs: number;
  beginTimeMs: number;
  endTimeMs: number;
  stepMs: number;
  speed: number;
  error: string | null;
  /** Run identity fields; null when the bridge does not know them. */
  seed: number | null;
  scenarioHash: string | null;
}

const RUN_STATES: readonly RunState[] = ['loading', 'running', 'paused', 'finished', 'error'];

export type ConnectionStatus = 'connecting' | 'open' | 'closed' | 'error';

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function isFiniteNumber(value: unknown): value is number {
  return typeof value === 'number' && Number.isFinite(value);
}

function requireString(record: Record<string, unknown>, field: string): string {
  const value = record[field];
  if (typeof value !== 'string') throw new BridgeProtocolError(`Snapshot field "${field}" must be a string`);
  return value;
}

function requireNumber(record: Record<string, unknown>, field: string): number {
  const value = record[field];
  if (!isFiniteNumber(value)) throw new BridgeProtocolError(`Snapshot field "${field}" must be a finite number`);
  return value;
}

function rejectNewerVersion(kind: string, version: number, supported: number): void {
  if (version > supported) {
    throw new BridgeProtocolError(
      `${kind} schema version ${version} is newer than the supported version ${supported}; upgrade this frontend`,
    );
  }
}

/** Validate and normalise one bridge frame. Throws `BridgeProtocolError`. */
export function parseBridgeMessage(raw: string): BridgeMessage {
  let value: unknown;
  try {
    value = JSON.parse(raw);
  } catch {
    throw new BridgeProtocolError('Bridge frame is not valid JSON');
  }
  if (!isRecord(value)) throw new BridgeProtocolError('Bridge frame must be a JSON object');

  if (typeof value.type === 'string') {
    if (value.type === 'scene') {
      const version = value.schemaVersion;
      if (!isFiniteNumber(version)) throw new BridgeProtocolError('Scene frame is missing numeric "schemaVersion"');
      rejectNewerVersion('Scene', version, SCENE_SCHEMA_VERSION);
      if (typeof value.netXml !== 'string' || value.netXml.trim() === '') {
        throw new BridgeProtocolError('Scene frame is missing the "netXml" payload');
      }
      return { kind: 'scene', netXml: value.netXml };
    }
    if (value.type === 'status') return { kind: 'status', status: parseRunStatus(value) };
    throw new BridgeProtocolError(`Unsupported bridge frame type "${value.type}"`);
  }

  return { kind: 'snapshot', snapshot: parseSnapshot(value) };
}

function optionalString(record: Record<string, unknown>, field: string): string | null {
  const value = record[field];
  if (value === undefined || value === null) return null;
  if (typeof value !== 'string') throw new BridgeProtocolError(`Status field "${field}" must be a string`);
  return value;
}

function parseRunStatus(value: Record<string, unknown>): BridgeRunStatus {
  const version = value.schemaVersion;
  if (!isFiniteNumber(version)) throw new BridgeProtocolError('Status frame is missing numeric "schemaVersion"');
  rejectNewerVersion('Status', version, STATUS_SCHEMA_VERSION);
  const state = value.state;
  if (typeof state !== 'string' || !RUN_STATES.includes(state as RunState)) {
    throw new BridgeProtocolError(`Status frame has unknown state ${JSON.stringify(state)}`);
  }
  const seed = value.seed;
  if (seed !== undefined && seed !== null && !isFiniteNumber(seed)) {
    throw new BridgeProtocolError('Status field "seed" must be a finite number');
  }
  return {
    state: state as RunState,
    finished: state === 'finished',
    simTimeMs: requireNumber(value, 'simTimeMs'),
    beginTimeMs: requireNumber(value, 'beginTimeMs'),
    endTimeMs: requireNumber(value, 'endTimeMs'),
    stepMs: requireNumber(value, 'stepMs'),
    speed: requireNumber(value, 'speed'),
    error: optionalString(value, 'error'),
    seed: seed === undefined || seed === null ? null : (seed as number),
    scenarioHash: optionalString(value, 'scenarioHash'),
  };
}

function parseSnapshot(value: Record<string, unknown>): Snapshot {
  const version = value.schemaVersion;
  if (!isFiniteNumber(version)) throw new BridgeProtocolError('Snapshot is missing numeric "schemaVersion"');
  rejectNewerVersion('Snapshot', version, SNAPSHOT_SCHEMA_VERSION);

  const simTimeMs = requireNumber(value, 'simTimeMs');
  const rawVehicles = value.vehicles;
  const rawTrafficLights = value.trafficLights;
  if (!Array.isArray(rawVehicles)) throw new BridgeProtocolError('Snapshot field "vehicles" must be an array');
  if (!Array.isArray(rawTrafficLights)) {
    throw new BridgeProtocolError('Snapshot field "trafficLights" must be an array');
  }

  const vehicles = rawVehicles.map((entry, index) => {
    if (!isRecord(entry)) throw new BridgeProtocolError(`Snapshot vehicles[${index}] must be an object`);
    const vehicle: Snapshot['vehicles'][number] = {
      id: requireString(entry, 'id'),
      typeId: requireString(entry, 'typeId'),
      x: requireNumber(entry, 'x'),
      y: requireNumber(entry, 'y'),
      angleDeg: requireNumber(entry, 'angleDeg'),
      speedMps: requireNumber(entry, 'speedMps'),
      roadId: requireString(entry, 'roadId'),
      laneId: requireString(entry, 'laneId'),
      lanePositionM: requireNumber(entry, 'lanePositionM'),
    };
    // Optional in v2 and absent in v1: a missing waiting time stays missing.
    if (entry.waitingTimeS !== undefined && entry.waitingTimeS !== null) {
      if (!isFiniteNumber(entry.waitingTimeS)) {
        throw new BridgeProtocolError(`Snapshot field "waitingTimeS" must be a finite number`);
      }
      vehicle.waitingTimeS = entry.waitingTimeS;
    }
    return vehicle;
  });

  const trafficLights = rawTrafficLights.map((entry, index) => {
    if (!isRecord(entry)) throw new BridgeProtocolError(`Snapshot trafficLights[${index}] must be an object`);
    return {
      id: requireString(entry, 'id'),
      phaseIndex: requireNumber(entry, 'phaseIndex'),
      phaseName: requireString(entry, 'phaseName'),
      state: requireString(entry, 'state'),
    };
  });

  return { schemaVersion: version, simTimeMs, vehicles, trafficLights };
}

/** The subset of the DOM `WebSocket` the client needs; injectable for tests. */
export interface BridgeSocket {
  onopen: (() => void) | null;
  onclose: (() => void) | null;
  onerror: (() => void) | null;
  onmessage: ((event: { data: unknown }) => void) | null;
  close(): void;
}

export interface BridgeHandlers {
  onStatus: (status: ConnectionStatus) => void;
  onScene: (netXml: string) => void;
  onSnapshot: (snapshot: Snapshot) => void;
  onError: (message: string) => void;
  /** `{"type":"status"}` run frames; optional so polling clients still work. */
  onRunStatus?: (status: BridgeRunStatus) => void;
}

function openWebSocket(url: string): BridgeSocket {
  return new WebSocket(url) as unknown as BridgeSocket;
}

/**
 * Open a bridge connection. Returns a disconnect function; call it when the
 * owning component unmounts. Bad frames go to `onError` and leave the
 * connection open — one malformed message must not kill playback.
 */
export function connectBridge(
  url: string,
  handlers: BridgeHandlers,
  createSocket: (url: string) => BridgeSocket = openWebSocket,
): () => void {
  let socket: BridgeSocket;
  try {
    socket = createSocket(url);
  } catch (error) {
    handlers.onStatus('error');
    handlers.onError(`Could not open ${url}: ${error instanceof Error ? error.message : String(error)}`);
    return () => {};
  }

  handlers.onStatus('connecting');
  socket.onopen = () => handlers.onStatus('open');
  socket.onclose = () => handlers.onStatus('closed');
  socket.onerror = () => {
    handlers.onStatus('error');
    handlers.onError(`WebSocket error on ${url}`);
  };
  socket.onmessage = (event) => {
    if (typeof event.data !== 'string') {
      handlers.onError('Bridge sent a non-text frame; only JSON text frames are supported');
      return;
    }
    try {
      const message = parseBridgeMessage(event.data);
      if (message.kind === 'scene') handlers.onScene(message.netXml);
      else if (message.kind === 'status') handlers.onRunStatus?.(message.status);
      else handlers.onSnapshot(message.snapshot);
    } catch (error) {
      handlers.onError(error instanceof Error ? error.message : String(error));
    }
  };

  return () => {
    socket.onopen = null;
    socket.onclose = null;
    socket.onerror = null;
    socket.onmessage = null;
    socket.close();
  };
}

export interface BridgeState {
  status: ConnectionStatus;
  error: string | null;
  scene: NetworkScene | null;
  sceneError: string | null;
  frames: Snapshot[];
  run: BridgeRunStatus | null;
  endpoint: string;
  reconnect: () => void;
}

/** Append a batch of streamed steps, dropping repeats and keeping the recording cap. */
export function appendSnapshots(current: Snapshot[], batch: Snapshot[]): Snapshot[] {
  if (batch.length === 0) return current;
  const next = current.slice();
  for (const snapshot of batch) {
    const previous = next[next.length - 1];
    if (previous && snapshot.simTimeMs <= previous.simTimeMs) continue;
    next.push(snapshot);
  }
  return next.length > MAX_RECORDED_FRAMES ? next.slice(next.length - MAX_RECORDED_FRAMES) : next;
}

/** Connect to the bridge and record the scene, run status and step stream. */
export function useBridge(url: string = BRIDGE_URL): BridgeState {
  const [status, setStatus] = useState<ConnectionStatus>('connecting');
  const [error, setError] = useState<string | null>(null);
  const [scene, setScene] = useState<NetworkScene | null>(null);
  const [sceneError, setSceneError] = useState<string | null>(null);
  const [frames, setFrames] = useState<Snapshot[]>([]);
  const [run, setRun] = useState<BridgeRunStatus | null>(null);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    setStatus('connecting');
    setError(null);
    setScene(null);
    setSceneError(null);
    setFrames([]);
    setRun(null);
    // A fast run streams many steps per second. Publish them in 200 ms batches:
    // one React render and one results pass per batch, not per animation frame,
    // and no step is dropped from the recording.
    const pending: Snapshot[] = [];
    let timer: number | null = null;
    let alive = true;
    const flush = () => {
      timer = null;
      if (!alive || pending.length === 0) return;
      const batch = pending.splice(0, pending.length);
      setFrames((current) => appendSnapshots(current, batch));
    };
    const queue = (snapshot: Snapshot) => {
      pending.push(snapshot);
      if (timer === null) timer = window.setTimeout(flush, 200);
    };
    const stop = connectBridge(url, {
      onStatus: setStatus,
      onError: setError,
      onRunStatus: setRun,
      onScene: (netXml) => {
        // The bridge sends a scene on connect and when POST /run rebuilt the
        // network: either way a new run starts, so old steps must not mix in.
        pending.length = 0;
        setFrames([]);
        setRun(null);
        try {
          setScene(parseNetXml(netXml));
          setSceneError(null);
        } catch (parseError) {
          setScene(null);
          setSceneError(parseError instanceof Error ? parseError.message : String(parseError));
        }
      },
      onSnapshot: queue,
    });
    return () => {
      alive = false;
      if (timer !== null) window.clearTimeout(timer);
      stop();
    };
  }, [url, attempt]);

  const reconnect = useCallback(() => setAttempt((current) => current + 1), []);

  return { status, error, scene, sceneError, frames, run, endpoint: url, reconnect };
}
