import { describe, expect, it, vi } from 'vitest';
import {
  BridgeProtocolError,
  appendSnapshots,
  connectBridge,
  parseBridgeMessage,
  type BridgeHandlers,
  type BridgeSocket,
  type ConnectionStatus,
} from './bridge';

const VEHICLE = {
  id: 'car-1',
  typeId: 'car',
  x: 1.5,
  y: -2,
  angleDeg: 90,
  speedMps: 8,
  roadId: 'east',
  laneId: 'east_0',
  lanePositionM: 3,
};

const SNAPSHOT = JSON.stringify({
  schemaVersion: 1,
  simTimeMs: 1_500,
  vehicles: [VEHICLE],
  trafficLights: [{ id: 'tls', phaseIndex: 0, phaseName: 'NS green', state: 'GGrr' }],
});

const WAITING_SNAPSHOT = JSON.stringify({
  schemaVersion: 2,
  simTimeMs: 2_500,
  vehicles: [{ ...VEHICLE, waitingTimeS: 12.3 }],
  trafficLights: [{ id: 'tls', phaseIndex: 0, phaseName: 'NS green', state: 'GGrr' }],
});

const SCENE = JSON.stringify({ type: 'scene', schemaVersion: 1, netXml: '<net/>' });

const STATUS = JSON.stringify({
  type: 'status',
  schemaVersion: 1,
  state: 'running',
  simTimeMs: 1_500,
  beginTimeMs: 0,
  endTimeMs: 600_000,
  stepMs: 1_000,
  speed: 1,
  error: null,
  seed: 42,
  scenarioHash: 'abc123',
});

class FakeSocket implements BridgeSocket {
  onopen: (() => void) | null = null;
  onclose: (() => void) | null = null;
  onerror: (() => void) | null = null;
  onmessage: ((event: { data: unknown }) => void) | null = null;
  closed = false;
  close() {
    this.closed = true;
  }
}

function handlers(overrides: Partial<BridgeHandlers> = {}): BridgeHandlers {
  return {
    onStatus: vi.fn(),
    onScene: vi.fn(),
    onSnapshot: vi.fn(),
    onError: vi.fn(),
    ...overrides,
  };
}

describe('bridge protocol', () => {
  it('accepts a bare v1 snapshot frame and normalises its fields', () => {
    const message = parseBridgeMessage(SNAPSHOT);
    if (message.kind !== 'snapshot') throw new Error('expected a snapshot');
    expect(message.snapshot).toEqual({
      schemaVersion: 1,
      simTimeMs: 1_500,
      vehicles: [VEHICLE],
      trafficLights: [{ id: 'tls', phaseIndex: 0, phaseName: 'NS green', state: 'GGrr' }],
    });
  });

  it('carries the schema 2 waiting time through to the snapshot', () => {
    const message = parseBridgeMessage(WAITING_SNAPSHOT);
    if (message.kind !== 'snapshot') throw new Error('expected a snapshot');
    expect(message.snapshot.schemaVersion).toBe(2);
    expect(message.snapshot.vehicles[0].waitingTimeS).toBe(12.3);
    // A payload without one must not gain a fabricated zero.
    expect(parseBridgeMessage(SNAPSHOT)).toMatchObject({ snapshot: { vehicles: [VEHICLE] } });
  });

  it('accepts a scene frame with the net.xml payload', () => {
    const message = parseBridgeMessage(SCENE);
    expect(message).toEqual({ kind: 'scene', netXml: '<net/>' });
  });

  it('accepts a status frame and carries the run identity', () => {
    const message = parseBridgeMessage(STATUS);
    if (message.kind !== 'status') throw new Error('expected a status frame');
    expect(message.status.state).toBe('running');
    expect(message.status.finished).toBe(false);
    expect(message.status.seed).toBe(42);
    expect(message.status.scenarioHash).toBe('abc123');
    expect(message.status.endTimeMs).toBe(600_000);

    const finished = JSON.parse(STATUS);
    finished.state = 'finished';
    const done = parseBridgeMessage(JSON.stringify(finished));
    if (done.kind !== 'status') throw new Error('expected a status frame');
    expect(done.status.finished).toBe(true);
  });

  it('rejects an unknown run state instead of guessing', () => {
    const unknown = JSON.parse(STATUS);
    unknown.state = 'teleported';
    expect(() => parseBridgeMessage(JSON.stringify(unknown))).toThrow(/unknown state/);
  });

  it('rejects newer schema versions with a clear message', () => {
    const newerSnapshot = JSON.stringify({ ...JSON.parse(WAITING_SNAPSHOT), schemaVersion: 3 });
    expect(() => parseBridgeMessage(newerSnapshot)).toThrow(/newer than the supported version 2/);
    const newerScene = JSON.stringify({ type: 'scene', schemaVersion: 2, netXml: '<net/>' });
    expect(() => parseBridgeMessage(newerScene)).toThrow(/upgrade this frontend/);
  });

  it('rejects malformed frames instead of guessing', () => {
    expect(() => parseBridgeMessage('not json')).toThrow(BridgeProtocolError);
    expect(() => parseBridgeMessage('[]')).toThrow(/must be a JSON object/);
    expect(() => parseBridgeMessage(JSON.stringify({ ...JSON.parse(SNAPSHOT), vehicles: 'none' }))).toThrow(
      /"vehicles" must be an array/,
    );
    expect(() => parseBridgeMessage(JSON.stringify({ ...JSON.parse(SNAPSHOT), vehicles: [{ id: 1 }] }))).toThrow(
      /vehicles\[0\] must be an object|"id" must be a string/,
    );
    expect(() => parseBridgeMessage(JSON.stringify({ type: 'metrics', schemaVersion: 1 }))).toThrow(
      /Unsupported bridge frame type/,
    );
    expect(() =>
      parseBridgeMessage(
        JSON.stringify({ ...JSON.parse(SNAPSHOT), vehicles: [{ ...VEHICLE, waitingTimeS: 'lots' }] }),
      ),
    ).toThrow(/"waitingTimeS" must be a finite number/);
    expect(() => parseBridgeMessage(JSON.stringify({ type: 'scene', netXml: '<net/>' }))).toThrow(
      /schemaVersion/,
    );
  });
});

describe('bridge client', () => {
  it('appends a streamed batch in order, dropping repeats and capping the recording', () => {
    const step = (simTimeMs: number) =>
      ({ schemaVersion: 1, simTimeMs, vehicles: [], trafficLights: [] }) as Parameters<typeof appendSnapshots>[1][number];
    const first = appendSnapshots([], [step(0), step(100), step(100), step(200)]);
    expect(first.map((frame) => frame.simTimeMs)).toEqual([0, 100, 200]);
    expect(appendSnapshots(first, [step(50), step(300)]).map((frame) => frame.simTimeMs)).toEqual([0, 100, 200, 300]);
    expect(appendSnapshots([], [])).toEqual([]);
  });

  it('reports connection state and dispatches frames', () => {
    const socket = new FakeSocket();
    const statuses: ConnectionStatus[] = [];
    const received: string[] = [];
    const onError = vi.fn();
    const disconnect = connectBridge(
      'ws://localhost:8080',
      {
        onStatus: (status) => statuses.push(status),
        onScene: (netXml) => received.push(netXml),
        onSnapshot: (snapshot) => received.push(`snapshot:${snapshot.simTimeMs}`),
        onRunStatus: (status) => received.push(`run:${status.state}`),
        onError,
      },
      () => socket,
    );

    expect(statuses).toEqual(['connecting']);
    socket.onopen?.();
    socket.onmessage?.({ data: SCENE });
    socket.onmessage?.({ data: STATUS });
    socket.onmessage?.({ data: SNAPSHOT });
    expect(statuses).toEqual(['connecting', 'open']);
    expect(received).toEqual(['<net/>', 'run:running', 'snapshot:1500']);
    expect(onError).not.toHaveBeenCalled();

    socket.onclose?.();
    expect(statuses.at(-1)).toBe('closed');

    disconnect();
    expect(socket.closed).toBe(true);
    expect(socket.onmessage).toBeNull();
  });

  it('keeps the connection open after a bad frame and reports it', () => {
    const socket = new FakeSocket();
    const onError = vi.fn();
    connectBridge('ws://localhost:8080', handlers({ onError }), () => socket);
    socket.onmessage?.({ data: '{"schemaVersion":99}' });
    socket.onmessage?.({ data: new ArrayBuffer(2) });
    expect(onError).toHaveBeenCalledTimes(2);
    expect(onError.mock.calls[0][0]).toMatch(/newer than the supported version/);
    expect(onError.mock.calls[1][0]).toMatch(/non-text frame/);
  });

  it('reports a socket that cannot be created', () => {
    const onStatus = vi.fn();
    const onError = vi.fn();
    const disconnect = connectBridge(
      'ws://127.0.0.1:8080',
      handlers({ onStatus, onError }),
      () => {
        throw new Error('blocked');
      },
    );
    expect(onStatus).toHaveBeenCalledWith('error');
    expect(onError.mock.calls[0][0]).toMatch(/Could not open ws:\/\/127\.0\.0\.1:8080/);
    expect(() => disconnect()).not.toThrow();
  });
});
