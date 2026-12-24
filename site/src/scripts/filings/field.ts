import { LOGO_TOP, WORD_WIDTH, type Magnet } from "../logo";
import type { Box } from "./stage";

export interface Pole {
  x: number;
  y: number;
  /** 1 gives, -1 takes, as in school. */
  charge: 1 | -1;
}

export interface Pull {
  angle: number;
  strength: number;
  /** How far the nearest pole is. */
  distance: number;
}

/** How a filing at a point is pulled by the poles. */
export function pullAt(poles: readonly Pole[], x: number, y: number): Pull {
  let across = 0;
  let down = 0;
  let nearest = Infinity;
  for (const pole of poles) {
    const dx = x - pole.x;
    const dy = y - pole.y;
    const squared = dx * dx + dy * dy + 60;
    across += (pole.charge * dx) / squared;
    down += (pole.charge * dy) / squared;
    nearest = Math.min(nearest, squared);
  }
  return { angle: Math.atan2(down, across), strength: Math.hypot(across, down), distance: Math.sqrt(nearest) };
}

/** How many pixels one unit of the logo's grid is, for a logo in that box. */
export const scaleOf = (logo: Box): number => logo.width / WORD_WIDTH;

/** The two tips of the magnet of a logo in that box. */
export function polesOf(magnet: Magnet, logo: Box): Pole[] {
  const scale = scaleOf(logo);
  const y = logo.top + (magnet.bottom - LOGO_TOP) * scale - 3;
  return [
    { x: logo.left + (magnet.x + magnet.leg / 2) * scale, y, charge: 1 },
    { x: logo.left + (magnet.x + magnet.width - magnet.leg / 2) * scale, y, charge: -1 },
  ];
}
