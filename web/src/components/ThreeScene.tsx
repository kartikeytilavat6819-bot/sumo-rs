import { useEffect, useRef, useState } from 'react';
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { LOS_BASIS, losEstimate } from '../lib/los';
import type { NetworkScene } from '../lib/netScene';
import { QualityGovernor } from '../lib/quality';
import { laneSpeedLimits } from '../lib/results';
import { buildStaticScene, VehicleLayer, VEHICLE_LENGTH_M, type OverlayState } from '../lib/sceneBuild';
import { buildStreetscape } from '../lib/streetscape';
import type { Snapshot } from '../lib/timeline';
import { KIND_BUS, PoseBuffer, queueSummary } from '../lib/vehiclePoses';
import { Icon } from './Icon';
import '../scene.css';

export type CameraView = 'perspective' | 'top' | 'follow';

interface ThreeSceneProps {
  /** Network parsed from the bridge scene frame, or null while waiting. */
  network: NetworkScene | null;
  /** Recorded snapshots; the scene interpolates them itself every animation frame. */
  frames: Snapshot[];
  /** Playhead from the transport (updated ~10 Hz); extrapolated per frame while playing. */
  playheadMs: number;
  playing: boolean;
  speed: number;
  view: CameraView;
  onViewChange: (view: CameraView) => void;
  statusLabel: string;
  /** Run-average delay (s/veh) and its sample size, for the LOS estimate. */
  delay?: { value: number | null; sampleSize: number };
}

interface Focus {
  x: number;
  z: number;
  size: number;
}

/** Exposed on `window.__sumoScene` for the FPS harness. */
export interface SceneStats {
  fps: number;
  frameMs: number;
  drawCalls: number;
  triangles: number;
  quality: string;
  vehicles: number;
  pixelRatio: number;
}

const DEFAULT_FOCUS: Focus = { x: 0, z: 0, size: 160 };
/** Transport step (ms of playhead per tick at speed 1); App advances in 100 ms quanta. */
const TICK_MS = 100;

function focusFor(network: NetworkScene | null): Focus {
  if (!network) return DEFAULT_FOCUS;
  const { minX, minY, maxX, maxY } = network.bounds;
  return { x: (minX + maxX) / 2, z: -(minY + maxY) / 2, size: Math.max(maxX - minX, maxY - minY, 120) };
}

const VIEWS: { id: CameraView; label: string; icon: 'cube' | 'top' | 'arrow' }[] = [
  { id: 'perspective', label: 'Orbit', icon: 'cube' },
  { id: 'top', label: 'Top', icon: 'top' },
  { id: 'follow', label: 'Follow', icon: 'arrow' },
];

const showPerf = () => typeof window !== 'undefined' && new URLSearchParams(window.location.search).has('perf');

export function ThreeScene({ network, frames, playheadMs, playing, speed, view, onViewChange, statusLabel, delay }: ThreeSceneProps) {
  const mountRef = useRef<HTMLDivElement>(null);
  const queueRef = useRef<HTMLSpanElement>(null);
  const followRef = useRef<HTMLSpanElement>(null);
  const perfRef = useRef<HTMLDivElement>(null);
  const cameraRef = useRef<THREE.PerspectiveCamera | null>(null);
  const controlsRef = useRef<OrbitControls | null>(null);
  const focusRef = useRef<Focus>(DEFAULT_FOCUS);
  const viewRef = useRef(view);
  const followIdRef = useRef<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [overlays, setOverlays] = useState<OverlayState>({ speed: true, queues: true });
  const overlaysRef = useRef(overlays);
  overlaysRef.current = overlays;
  viewRef.current = view;

  // Transport state for the render loop, stamped so it can extrapolate between ticks.
  const clockRef = useRef({ frames, playheadMs, playing, speed, stampedAt: 0 });
  const clock = clockRef.current;
  if (clock.playheadMs !== playheadMs || clock.playing !== playing || clock.frames !== frames || clock.speed !== speed) {
    clockRef.current = { frames, playheadMs, playing, speed, stampedAt: typeof performance === 'undefined' ? 0 : performance.now() };
  }

  useEffect(() => {
    const mount = mountRef.current;
    if (!mount || !network) return;

    let renderer: THREE.WebGLRenderer;
    try {
      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: false, powerPreference: 'high-performance' });
    } catch {
      setError('WebGL is unavailable. Playback controls and tables still work, but the 3D view cannot start.');
      return;
    }
    setError(null);
    const reducedMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
    const governor = new QualityGovernor(window.devicePixelRatio > 2 ? 1 : 0);
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFShadowMap;
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.05;
    const canvas = renderer.domElement;
    canvas.setAttribute('role', 'img');
    canvas.setAttribute(
      'aria-label',
      '3D view of the simulated network. Vehicles are coloured by speed; red discs mark stopped vehicles; signal lamps show the current phase. Focus and use the arrow keys to pan, drag to orbit, scroll to zoom.',
    );
    canvas.tabIndex = 0;
    mount.appendChild(canvas);

    const scene = new THREE.Scene();
    const sky = new THREE.Color('#cdd9de');
    scene.background = sky;
    const focus = focusFor(network);
    focusRef.current = focus;
    scene.fog = new THREE.Fog(sky, focus.size * 1.3, focus.size * 3.4);

    const camera = new THREE.PerspectiveCamera(42, 1, 0.5, focus.size * 8);
    cameraRef.current = camera;
    const controls = new OrbitControls(camera, canvas);
    controlsRef.current = controls;
    controls.enableDamping = !reducedMotion;
    controls.dampingFactor = 0.08;
    controls.minDistance = 4;
    controls.maxDistance = focus.size * 3;
    controls.maxPolarAngle = Math.PI / 2.08;
    controls.listenToKeyEvents(canvas);
    controls.keyPanSpeed = 14;

    scene.add(new THREE.HemisphereLight('#eef6ff', '#5d6b55', 1.35));
    const sun = new THREE.DirectionalLight('#fff1d6', 2.6);
    const shadowHalf = Math.min(focus.size * 0.75, 400);
    sun.position.set(focus.x - focus.size * 0.6, focus.size * 0.9 + 60, focus.z + focus.size * 0.4);
    sun.target.position.set(focus.x, 0, focus.z);
    sun.castShadow = true;
    Object.assign(sun.shadow.camera, { left: -shadowHalf, right: shadowHalf, top: shadowHalf, bottom: -shadowHalf, near: 1, far: focus.size * 4 + 200 });
    sun.shadow.bias = -0.0004;
    sun.shadow.normalBias = 0.6;
    scene.add(sun.target, sun);

    const layout = buildStreetscape(network);
    const statics = buildStaticScene(layout, focus);
    scene.add(statics.group);
    const vehicles = new VehicleLayer();
    scene.add(vehicles.group);
    const poses = new PoseBuffer();
    const laneLimits = laneSpeedLimits(network);

    const resize = () => {
      const width = Math.max(mount.clientWidth, 1);
      const height = Math.max(mount.clientHeight, 1);
      renderer.setSize(width, height, false);
      camera.aspect = width / height;
      camera.updateProjectionMatrix();
      lastWidth = width;
      lastHeight = height;
    };
    let lastWidth = 0;
    let lastHeight = 0;
    const applyQuality = () => {
      const level = governor.current;
      renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, level.maxPixelRatio));
      // Toggling a light's castShadow changes the lights hash, so programs recompile correctly.
      sun.castShadow = level.shadows;
      if (sun.shadow.mapSize.x !== level.shadowMapSize) {
        sun.shadow.mapSize.set(level.shadowMapSize, level.shadowMapSize);
        sun.shadow.map?.dispose();
        sun.shadow.map = null;
      }
      statics.detail.forEach((object) => (object.visible = level.detail));
      resize();
    };
    applyQuality();
    const resizeObserver = new ResizeObserver(resize);
    resizeObserver.observe(mount);

    const followTarget = new THREE.Vector3();
    const followCamera = new THREE.Vector3();
    let lastSnapshot: Snapshot | null = null;
    let lastTime = performance.now();
    let hudAt = 0;
    let fpsFrames = 0;
    let fpsSince = lastTime;
    const stats: SceneStats = { fps: 0, frameMs: 0, drawCalls: 0, triangles: 0, quality: governor.current.name, vehicles: 0, pixelRatio: renderer.getPixelRatio() };
    (window as unknown as { __sumoScene?: SceneStats }).__sumoScene = stats;
    const perf = showPerf();
    // ?perf only: lets the FPS harness break draw calls down by object name.
    if (perf) (window as unknown as { __sumoThree?: unknown }).__sumoThree = { scene, renderer };

    const followIndex = (): number => {
      const id = followIdRef.current;
      for (let index = 0; index < poses.count; index += 1) if (poses.ids[index] === id) return index;
      // The followed vehicle left: prefer a bus, else the first vehicle.
      let pick = -1;
      for (let index = 0; index < poses.count && pick < 0; index += 1) if (poses.kind[index] === KIND_BUS) pick = index;
      if (pick < 0 && poses.count > 0) pick = 0;
      followIdRef.current = pick < 0 ? null : poses.ids[pick];
      return pick;
    };

    let animationFrame = 0;
    const animate = (now: number) => {
      animationFrame = requestAnimationFrame(animate);
      // Self-heal a missed ResizeObserver event (the card changes height when a run starts).
      if (mount.clientWidth !== lastWidth || mount.clientHeight !== lastHeight) resize();
      const frameMs = now - lastTime;
      lastTime = now;
      if (governor.sample(frameMs)) applyQuality();

      // Client-side interpolation: extrapolate the 10 Hz transport clock to this frame.
      const transport = clockRef.current;
      let timeMs = transport.playheadMs;
      if (transport.playing) timeMs += Math.min((now - transport.stampedAt) * transport.speed, TICK_MS * transport.speed);
      poses.write(transport.frames, timeMs);
      vehicles.update(poses, overlaysRef.current, laneLimits);
      if (poses.current !== lastSnapshot) {
        lastSnapshot = poses.current;
        statics.signals.update(lastSnapshot);
        if (queueRef.current) {
          const queue = lastSnapshot ? queueSummary(lastSnapshot) : null;
          queueRef.current.textContent = !queue
            ? 'No vehicles recorded yet'
            : queue.worstRoadId === null
              ? `No queue · ${poses.count} moving`
              : `${queue.worstHalted} stopped on ${queue.worstRoadId} · ${queue.halted} stopped in total`;
        }
      }

      if (viewRef.current === 'follow') {
        const index = followIndex();
        if (index >= 0) {
          const yaw = ((90 - poses.angleDeg[index]) * Math.PI) / 180;
          const back = VEHICLE_LENGTH_M[poses.kind[index]] + 12;
          followTarget.set(poses.x[index], 1.2, -poses.y[index]);
          followCamera.set(followTarget.x - Math.cos(yaw) * back, 7, followTarget.z + Math.sin(yaw) * back);
          const blend = reducedMotion ? 1 : 0.12;
          camera.position.lerp(followCamera, blend);
          controls.target.lerp(followTarget, blend);
          camera.lookAt(controls.target);
        }
        if (now - hudAt > 250 && followRef.current) {
          followRef.current.textContent =
            index >= 0 ? `Following ${poses.ids[index]} · ${(poses.speedMps[index] * 3.6).toFixed(0)} km/h` : 'No vehicle to follow yet';
        }
      } else {
        controls.update();
      }

      renderer.render(scene, camera);
      fpsFrames += 1;
      if (now - fpsSince >= 500) {
        stats.fps = (fpsFrames * 1000) / (now - fpsSince);
        stats.frameMs = governor.averageMs;
        stats.drawCalls = renderer.info.render.calls;
        stats.triangles = renderer.info.render.triangles;
        stats.quality = governor.current.name;
        stats.vehicles = poses.count;
        stats.pixelRatio = renderer.getPixelRatio();
        fpsFrames = 0;
        fpsSince = now;
        if (perf && perfRef.current) {
          perfRef.current.textContent = `${stats.fps.toFixed(0)} fps · ${stats.drawCalls} draws · ${(stats.triangles / 1000).toFixed(0)}k tris · ${stats.quality} · ${stats.vehicles} veh`;
        }
      }
      if (now - hudAt > 250) hudAt = now;
    };
    animationFrame = requestAnimationFrame(animate);

    return () => {
      cancelAnimationFrame(animationFrame);
      resizeObserver.disconnect();
      controls.dispose();
      vehicles.dispose();
      const geometries = new Set<THREE.BufferGeometry>();
      const materials = new Set<THREE.Material>();
      statics.group.traverse((object) => {
        if (!(object instanceof THREE.Mesh)) return;
        geometries.add(object.geometry);
        (Array.isArray(object.material) ? object.material : [object.material]).forEach((material) => materials.add(material));
        if (object instanceof THREE.InstancedMesh) object.dispose();
      });
      geometries.forEach((geometry) => geometry.dispose());
      materials.forEach((material) => material.dispose());
      statics.textures.forEach((texture) => texture.dispose());
      sun.shadow.map?.dispose();
      renderer.dispose();
      canvas.remove();
      cameraRef.current = null;
      controlsRef.current = null;
    };
  }, [network]);

  useEffect(() => {
    const camera = cameraRef.current;
    const controls = controlsRef.current;
    if (!camera || !controls) return;
    const focus = focusRef.current;
    controls.enabled = view !== 'follow';
    if (view === 'follow') return;
    if (view === 'top') camera.position.set(focus.x, focus.size * 1.5, focus.z + 0.01);
    // Steep and pulled back: the junction, its approaches and the queues stay visible.
    else camera.position.set(focus.x + focus.size * 0.5, focus.size * 1.55, focus.z + focus.size * 0.62);
    controls.target.set(focus.x, 0, focus.z);
    controls.update();
  }, [view, network]);

  const followNext = () => {
    const current = clockRef.current;
    const snapshot = current.frames[current.frames.length - 1];
    const ids = snapshot?.vehicles.map((vehicle) => vehicle.id) ?? [];
    if (ids.length === 0) return;
    const position = ids.indexOf(followIdRef.current ?? '');
    followIdRef.current = ids[(position + 1) % ids.length];
  };

  const los = losEstimate(delay?.value, delay?.sampleSize ?? 0);
  const toggle = (key: keyof OverlayState) => setOverlays((current) => ({ ...current, [key]: !current[key] }));

  return (
    <div className="scene-wrap">
      <div className="scene-canvas" ref={mountRef} />
      <div className="scene-view-controls" role="group" aria-label="Camera view">
        {VIEWS.map((entry) => (
          <button
            key={entry.id}
            type="button"
            className={view === entry.id ? 'active' : ''}
            aria-pressed={view === entry.id}
            onClick={() => onViewChange(entry.id)}
          >
            <Icon name={entry.icon} size={15} /> {entry.label}
          </button>
        ))}
        {view === 'follow' && (
          <button type="button" onClick={followNext}>
            Next vehicle
          </button>
        )}
      </div>
      {network && (
        <section className="scene-hud" aria-label="Live traffic readout">
          <p className="scene-hud-row">
            <span className="scene-hud-label">Longest queue</span>
            <span ref={queueRef} aria-live="polite">
              No vehicles recorded yet
            </span>
          </p>
          <p className="scene-hud-row" title={LOS_BASIS}>
            <span className="scene-hud-label">Level of service</span>
            {los ? (
              <span>
                <strong className={`scene-los scene-los-${los}`}>{los}</strong> estimate · {delay!.value!.toFixed(1)} s/veh avg time loss (n=
                {delay!.sampleSize})
              </span>
            ) : (
              <span>Not measured: no vehicle has a delay sample yet</span>
            )}
          </p>
          {view === 'follow' && (
            <p className="scene-hud-row">
              <span ref={followRef}>Waiting for a vehicle</span>
            </p>
          )}
          <div className="scene-overlays" role="group" aria-label="Map overlays">
            <button type="button" aria-pressed={overlays.speed} onClick={() => toggle('speed')}>
              Speed colours
            </button>
            <button type="button" aria-pressed={overlays.queues} onClick={() => toggle('queues')}>
              Queue markers
            </button>
          </div>
          {overlays.speed && (
            <ul className="scene-legend" aria-label="Speed colour legend">
              <li><i className="swatch stopped" /> stopped</li>
              <li><i className="swatch slow" /> under half the limit</li>
              <li><i className="swatch flowing" /> flowing</li>
            </ul>
          )}
        </section>
      )}
      <div className="scene-compass" aria-hidden="true"><span>N</span><Icon name="arrow" size={17} /></div>
      <div className="scene-hint">Drag to orbit · Scroll to zoom · Arrow keys pan</div>
      {network && showPerf() && <div className="scene-perf" ref={perfRef} aria-hidden="true" />}
      {!network && (
        <div className="scene-empty" role="status">
          <strong>Waiting for a SUMO network</strong>
          <p>
            {statusLabel}. The view draws the network as soon as the simulation sends it.
            {frames.length > 0 ? ` ${frames.length} steps recorded so far.` : ''}
          </p>
        </div>
      )}
      {error && <div className="scene-error" role="alert">{error}</div>}
    </div>
  );
}
