import { clamp, scatter } from "../numbers";
import type { Canvas } from "./stage";

/** One filing: a small needle on a spring. */
export interface Needle {
  x: number;
  y: number;
  /** The angle at which it lies when nothing pulls. */
  home: number;
  angle: number;
  spin: number;
  length: number;
  /** How strongly it is pulled now, 0 to 1. */
  pull: number;
  /** How much of it is seen, 0 to 1. */
  shown: number;
  isTinted: boolean;
}

/** Lays needles over a canvas, a little out of line. `shownAt` says how much is seen at a point, 0 for none. */
export function sheet(canvas: Canvas, gap: number, shownAt: (x: number, y: number) => number): Needle[] {
  const needles: Needle[] = [];
  let n = 0;
  for (let row = gap / 2; row < canvas.height + gap; row += gap) {
    for (let column = gap / 2; column < canvas.width + gap; column += gap) {
      n++;
      const x = column + (scatter(n) - 0.5) * gap * 0.95;
      const y = row + (scatter(n + 9e3) - 0.5) * gap * 0.95;
      const shown = shownAt(x, y);
      if (shown <= 0.02) continue;
      const home = scatter(n + 5e3) * Math.PI;
      const length = 0.75 + scatter(n + 7e3) * 0.6;
      needles.push({ x, y, home, angle: home, spin: 0, length, pull: 0, shown, isTinted: false });
    }
  }
  return needles;
}

/** An angle near another one. The looser it is held, the more of its own way a needle keeps. */
export const loosely = (needle: Needle, angle: number, looseness: number): number =>
  angle + (needle.home - 1.57) * looseness;

/** Turns a needle towards an angle. It has no front or back, so it turns at most a quarter. */
export function turn(needle: Needle, angle: number, pull: number, seconds: number): void {
  let way = (angle - needle.angle) % Math.PI;
  if (way > Math.PI / 2) way -= Math.PI;
  if (way < -Math.PI / 2) way += Math.PI;
  needle.spin += way * (30 + 90 * pull) * seconds;
  needle.spin *= Math.exp(-9 * seconds);
  needle.angle += needle.spin * seconds;
  needle.pull += (pull - needle.pull) * Math.min(1, seconds * 6);
}

const SHADES = 6;

/** Draws all needles. Those of one shade and colour are one stroke, so that thousands stay quick. */
export function paintNeedles(canvas: Canvas, needles: readonly Needle[], size: number): void {
  const { pen, width, height, ink, tint } = canvas;
  const groups = new Map<number, Needle[]>();
  for (const needle of needles) {
    if (needle.shown <= 0.02) continue;
    const shade = Math.min(SHADES - 1, Math.floor(clamp(needle.pull) * needle.shown * SHADES));
    const key = shade + (needle.isTinted ? SHADES : 0);
    const group = groups.get(key);
    if (group) group.push(needle);
    else groups.set(key, [needle]);
  }
  pen.clearRect(0, 0, width, height);
  for (const [key, group] of [...groups].sort(([a], [b]) => a - b)) {
    const strength = ((key % SHADES) + 0.5) / SHADES;
    pen.strokeStyle = `rgba(${key >= SHADES ? tint : ink},${(0.16 + 0.76 * strength).toFixed(2)})`;
    pen.lineWidth = 1 + 1.5 * strength;
    pen.beginPath();
    for (const { x, y, angle, length, pull, shown } of group) {
      const half = size * length * (0.45 + 0.75 * clamp(pull)) * (0.4 + 0.6 * shown);
      const dx = Math.cos(angle) * half;
      const dy = Math.sin(angle) * half;
      pen.moveTo(x - dx, y - dy);
      pen.lineTo(x + dx, y + dy);
    }
    pen.stroke();
  }
}
