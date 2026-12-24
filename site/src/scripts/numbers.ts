export const clamp = (value: number, low = 0, high = 1): number => Math.max(low, Math.min(high, value));

export const mix = (from: number, to: number, share: number): number => from + (to - from) * share;

export const smooth = (t: number): number => t * t * (3 - 2 * t);

/** A number from 0 to 1 that looks random and is the same on every visit. */
export function scatter(seed: number): number {
  const wave = Math.sin(seed * 127.1 + 311.7) * 43758.5453;
  return wave - Math.floor(wave);
}
