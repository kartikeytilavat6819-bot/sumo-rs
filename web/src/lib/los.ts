/**
 * Level-of-service letter from average delay.
 *
 * Thresholds are the HCM signalized-intersection control-delay bands (s/veh):
 * A ≤ 10, B ≤ 20, C ≤ 35, D ≤ 55, E ≤ 80, F > 80. Our input is SUMO-style
 * time loss against the lane speed limit (results.ts `delay`), not HCM control
 * delay, and the v/c > 1 rule for F is not applied, so every letter is labelled
 * an estimate.
 */
export type LosLetter = 'A' | 'B' | 'C' | 'D' | 'E' | 'F';

export const LOS_DELAY_THRESHOLDS_S: readonly [number, LosLetter][] = [
  [10, 'A'],
  [20, 'B'],
  [35, 'C'],
  [55, 'D'],
  [80, 'E'],
];

export const LOS_BASIS =
  'Estimate: HCM signalized delay bands (A ≤10, B ≤20, C ≤35, D ≤55, E ≤80 s/veh, F above) applied to average time loss, which is not HCM control delay.';

export function losFromDelay(delayS: number): LosLetter {
  for (const [limit, letter] of LOS_DELAY_THRESHOLDS_S) if (delayS <= limit) return letter;
  return 'F';
}

/** LOS estimate, or null when no vehicle has a measured delay yet. */
export function losEstimate(delayS: number | null | undefined, sampleSize: number): LosLetter | null {
  if (delayS === null || delayS === undefined || !Number.isFinite(delayS) || sampleSize <= 0) return null;
  return losFromDelay(delayS);
}
