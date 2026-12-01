/**
 * WebSocket client for the P11 browser bridge contract (`crates/sumo_api`).
 *
 * Transport framing is not fixed by the Rust crate, so it is fixed here:
 *
 * - A **scene** frame is a JSON text frame
 *   `{"type":"scene","schemaVersion":1,"netXml":"<net>…</net>"}`.
 * - A **step** frame is the bare `Snapshot` object from the contract
 *   (`schemaVersion`, `simTimeMs`, `vehicles[]`, `trafficLights[]`).
 *
 * Frames newer than the versions this client understands are rejected with a
 * message, never silently mangled.
 */
import { useCallback, useEffect, useState } from 'react';
import type { NetworkScene } from './netScene';
import { parseNetXml } from './netScene';
import type { Snapshot } from './timeline';

export const SNAPSHOT_SCHEMA_VERSION = 1;
export const SCENE_SCHEMA_VERSION = 1;

/** Default bridge endpoint; override with `VITE_BRIDGE_URL`. */
export const BRIDGE_URL =
  (import.meta.env.VITE_BRIDGE_URL as string | undefined)?.trim() || 'ws://127.0.0.1:8080';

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
  | { kind: 'snapshot'; snapshot: Snapshot };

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
    throw new BridgeProtocolError(`Unsupported bridge frame type "${value.type}"`);
  }

  return { kind: 'snapshot', snapshot: parseSnapshot(value) };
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
    return {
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
  endpoint: string;
  reconnect: () => void;
}

/** Connect to the bridge and record the scene and step stream. */
export function useBridge(url: string = BRIDGE_URL): BridgeState {
  const [status, setStatus] = useState<ConnectionStatus>('connecting');
  const [error, setError] = useState<string | null>(null);
  const [scene, setScene] = useState<NetworkScene | null>(null);
  const [sceneError, setSceneError] = useState<string | null>(null);
  const [frames, setFrames] = useState<Snapshot[]>([]);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    setStatus('connecting');
    setError(null);
    setScene(null);
    setSceneError(null);
    setFrames([]);
    return connectBridge(url, {
      onStatus: setStatus,
      onError: setError,
      onScene: (netXml) => {
        try {
          setScene(parseNetXml(netXml));
          setSceneError(null);
        } catch (parseError) {
          setScene(null);
          setSceneError(parseError instanceof Error ? parseError.message : String(parseError));
        }
      },
      onSnapshot: (snapshot) =>
        setFrames((current) => {
          const previous = current[current.length - 1];
          if (previous && snapshot.simTimeMs <= previous.simTimeMs) return current;
          const next = current.length >= MAX_RECORDED_FRAMES ? current.slice(1) : current.slice();
          next.push(snapshot);
          return next;
        }),
    });
  }, [url, attempt]);

  const reconnect = useCallback(() => setAttempt((current) => current + 1), []);

  return { status, error, scene, sceneError, frames, endpoint: url, reconnect };
}
