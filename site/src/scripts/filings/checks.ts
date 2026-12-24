import { clamp, mix, scatter, smooth } from "../numbers";
import { stage } from "./stage";

/** Where the first check stands and how far apart they are, as shares of the width. The CSS has the same. */
const FIRST = 0.1;
const APART = 0.16;
const CHECKS = 5;
const DONE = FIRST + CHECKS * APART;
/** How far the work spreads before each check, and after the last one. */
const lanes = [1, 0.74, 0.5, 0.3, 0.13, 0];

interface Work {
  /** How far it has come, as a share of the width. */
  x: number;
  offset: number;
  home: number;
  speed: number;
  length: number;
  /** The check that it fails, or 0. */
  fails: number;
  /** How far it is on its way back, 0 while it goes forward. */
  back: number;
  leftAt: number;
}

type Stroke = [x: number, y: number, angle: number, half: number];

function spreadAt(x: number): number {
  const passed = (x - FIRST) / APART;
  if (passed < 0) return 1;
  const i = Math.floor(clamp(passed + 1, 0, CHECKS));
  const share = passed >= CHECKS ? 1 : smooth(clamp((passed - Math.floor(passed)) * 2.6));
  return mix(lanes[Math.max(0, i - 1)] ?? 1, lanes[i] ?? 0, share);
}

function newWork(seed: number, x: number): Work {
  return {
    x,
    offset: (scatter(seed + 3) - 0.5) * 2,
    home: scatter(seed + 77) * Math.PI,
    speed: 0.045 + scatter(seed + 31) * 0.025,
    length: 0.7 + scatter(seed + 8) * 0.6,
    fails: scatter(seed + 5) < 0.12 ? 1 + Math.floor(scatter(seed + 55) * CHECKS) : 0,
    back: 0,
    leftAt: 0,
  };
}

/** The checks: loose work becomes one line, and failed work goes back. */
export function startChecks(): void {
  stage("checks", (canvas) => {
    let all: Work[] = [];
    let born = 0;
    const next = (i: number, x: number) => {
      born++;
      return newWork(i + 41 * born, x);
    };
    const sizes = () =>
      canvas.height < 260 ? { middle: 98, spread: 60, low: 186 } : { middle: 128, spread: 82, low: 248 };
    const strokes = (list: readonly Stroke[], style: string, width: number) => {
      const { pen } = canvas;
      pen.strokeStyle = style;
      pen.lineWidth = width;
      pen.beginPath();
      for (const [x, y, angle, half] of list) {
        const dx = Math.cos(angle) * half;
        const dy = Math.sin(angle) * half;
        pen.moveTo(x - dx, y - dy);
        pen.lineTo(x + dx, y + dy);
      }
      pen.stroke();
    };
    return {
      neverRests: true,
      fit() {
        const count = Math.round(clamp(canvas.width / 2.7, 150, 560));
        all = Array.from({ length: count }, (_, i) => next(i, scatter(i + 1)));
      },
      move(seconds) {
        const { middle, spread } = sizes();
        all.forEach((work, i) => {
          if (work.back > 0) {
            work.x -= work.speed * 2.1 * seconds;
            work.back = Math.min(1, work.back + seconds * 1.5);
            if (work.x < -0.02) all[i] = next(i, -0.02);
            return;
          }
          work.x += work.speed * seconds * (1 + work.x * 1.2);
          if (work.fails > 0 && work.x > FIRST + (work.fails - 1) * APART + 0.004) {
            work.back = 0.01;
            work.leftAt = middle + work.offset * spread * spreadAt(work.x);
          } else if (work.x > 1.02) all[i] = next(i, -0.02);
        });
      },
      paint() {
        const { pen, width, height, ink } = canvas;
        const { middle, spread, low } = sizes();
        const loose: Stroke[] = [];
        const inLine: Stroke[] = [];
        const sentBack: Stroke[] = [];
        for (const { x, offset, home, length, back, leftAt } of all) {
          if (back > 0) {
            const share = smooth(back);
            sentBack.push([x * width, mix(leftAt, low + offset * 6, share), (1 - share) * home, 8 * length]);
            continue;
          }
          const share = spreadAt(x);
          const y = middle + offset * spread * share;
          (share < 0.08 ? inLine : loose).push([x * width, y, share * (home - 1.57), (7 + 3 * (1 - share)) * length]);
        }
        const full = `rgb(${ink})`;
        pen.clearRect(0, 0, width, height);
        strokes(loose, `rgba(${ink},.78)`, 1.8);
        strokes(sentBack, "#f0b3a6", 2.4);
        pen.fillStyle = full;
        pen.fillRect(DONE * width, middle - 3, (1 - DONE) * width, 6);
        strokes(inLine, full, 3);
        pen.font = '700 15px "Fantasque Sans Mono", monospace';
        pen.fillText("done", DONE * width + 6, middle - 14);
        pen.fillStyle = "#f6cabf";
        pen.fillText("sent back, with the reason", Math.max(20, width * FIRST + 10), low + 26);
      },
    };
  });
}
