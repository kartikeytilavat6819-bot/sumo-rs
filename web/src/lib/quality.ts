/**
 * Adaptive render quality: drop a level when frame time stays over budget.
 *
 * The governor only sees frame durations, so it is testable without WebGL.
 * It needs a full window of slow frames after a warm-up (shader compiles and
 * the first shadow pass are slow) and a cool-down after each change, so one
 * hitch never costs quality. It climbs back only when frames are far under
 * budget for a long window, which avoids oscillating at the boundary.
 */
export interface QualityLevel {
  name: string;
  /** Upper bound on devicePixelRatio. */
  maxPixelRatio: number;
  shadows: boolean;
  shadowMapSize: number;
  /** Small street furniture (shrubs, ramps). */
  detail: boolean;
}

export const QUALITY_LEVELS: readonly QualityLevel[] = [
  { name: 'high', maxPixelRatio: 2, shadows: true, shadowMapSize: 2048, detail: true },
  { name: 'medium', maxPixelRatio: 1.5, shadows: true, shadowMapSize: 1024, detail: true },
  { name: 'low', maxPixelRatio: 1, shadows: false, shadowMapSize: 1024, detail: true },
  { name: 'minimum', maxPixelRatio: 0.75, shadows: false, shadowMapSize: 1024, detail: false },
];

export const TARGET_FPS = 60;
/** Step down when the window average is slower than this. */
export const DOWNGRADE_BELOW_FPS = 50;
const UPGRADE_FRAME_MS = 1000 / TARGET_FPS / 2;
const WINDOW = 90;
const WARMUP_FRAMES = 120;
const UPGRADE_WINDOWS = 6;
/** Frames longer than this are stalls (tab hidden, debugger) and are ignored. */
const STALL_MS = 250;

export class QualityGovernor {
  level: number;
  private readonly samples = new Float32Array(WINDOW);
  private filled = 0;
  private cursor = 0;
  private sum = 0;
  private seen = 0;
  private sinceChange = 0;
  private fastWindows = 0;

  constructor(startLevel = 0) {
    this.level = startLevel;
  }

  get current(): QualityLevel {
    return QUALITY_LEVELS[this.level];
  }

  /** Mean frame time over the window (ms), or 0 before any sample. */
  get averageMs(): number {
    return this.filled === 0 ? 0 : this.sum / this.filled;
  }

  /** Record one frame duration; returns true when the level changed. */
  sample(frameMs: number): boolean {
    if (!(frameMs > 0) || frameMs > STALL_MS) return false;
    this.sum += frameMs - this.samples[this.cursor];
    this.samples[this.cursor] = frameMs;
    this.cursor = (this.cursor + 1) % WINDOW;
    this.filled = Math.min(this.filled + 1, WINDOW);
    this.seen += 1;
    this.sinceChange += 1;
    if (this.seen < WARMUP_FRAMES || this.sinceChange < WINDOW) return false;

    const average = this.averageMs;
    if (average > 1000 / DOWNGRADE_BELOW_FPS && this.level < QUALITY_LEVELS.length - 1) {
      return this.change(this.level + 1);
    }
    if (this.cursor === 0) {
      this.fastWindows = average < UPGRADE_FRAME_MS ? this.fastWindows + 1 : 0;
      if (this.fastWindows >= UPGRADE_WINDOWS && this.level > 0) return this.change(this.level - 1);
    }
    return false;
  }

  private change(level: number): boolean {
    this.level = level;
    this.sinceChange = 0;
    this.fastWindows = 0;
    this.samples.fill(0);
    this.sum = 0;
    this.filled = 0;
    this.cursor = 0;
    return true;
  }
}
