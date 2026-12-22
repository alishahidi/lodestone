/** One letter of the word: its outline, where it stands, and whether it comes after the "n". */
interface Letter {
  x: number;
  width: number;
  path: string;
  afterMagnet?: boolean;
}

/** The letters on a 40 unit grid. There is no "n": that is the magnet. */
const LETTERS: Letter[] = [
  { x: 0, width: 8.5, path: "M2.5 4V30a3.5 3.5 0 0 0 3.5 3.5h2.5" },
  { x: 11.1, width: 19, path: "M9.5 16.5a7 7 0 0 1 7 7v3a7 7 0 0 1-14 0v-3a7 7 0 0 1 7-7z" },
  { x: 33.1, width: 19, path: "M16.5 4V36M16.5 23.5a7 7 0 0 0-14 0v3a7 7 0 0 0 14 0" },
  { x: 55.5, width: 19, path: "M2.5 25h14v-1.5a7 7 0 0 0-14 0v3a7 7 0 0 0 7 7h6" },
  { x: 76.9, width: 17.5, path: "M16 16.5H6.75a4.25 4.25 0 0 0 0 8.5h4a4.25 4.25 0 0 1 0 8.5H1.5" },
  { x: 96.4, width: 13.5, path: "M5 8V28.5a5 5 0 0 0 5 5h3.5M0 16.5h13" },
  { x: 111.9, width: 19, path: "M9.5 16.5a7 7 0 0 1 7 7v3a7 7 0 0 1-14 0v-3a7 7 0 0 1 7-7z" },
  { x: 156.3, width: 19, path: "M2.5 25h14v-1.5a7 7 0 0 0-14 0v3a7 7 0 0 0 7 7h6", afterMagnet: true },
];

/** Width of the whole word, on the same grid. */
export const WORD_WIDTH = 175.3;

/** The magnet's box, how thick its legs are, how tall its tips are, and the gap above them. */
interface Magnet {
  x: number;
  y: number;
  width: number;
  height: number;
  leg: number;
  tip: number;
  gap: number;
}

const ICON: Magnet = { x: 0, y: 4, width: 32, height: 32, leg: 9.6, tip: 8, gap: 2.4 };
/** The icon with edges that fall on whole pixels at 20 px. */
const SMALL_ICON: Magnet = { x: 1.6, y: 5.6, width: 28.8, height: 28.8, leg: 8, tip: 9.6, gap: 1.6 };
const LETTER_N: Magnet = { x: 134.1, y: 14, width: 19, height: 22, leg: 5, tip: 5.5, gap: 2 };

const clamp = (v: number) => Math.max(0, Math.min(1, v));
const mix = (a: number, b: number, p: number) => a + (b - a) * p;
const round = (v: number) => Math.round(v * 100) / 100;
const easeInOut = (v: number) => (v < 0.5 ? 4 * v ** 3 : 1 - (-2 * v + 2) ** 3 / 2);
const easeOut = (v: number) => 1 - (1 - v) ** 3;

function mixMagnet(a: Magnet, b: Magnet, p: number): Magnet {
  return {
    x: mix(a.x, b.x, p),
    y: mix(a.y, b.y, p),
    width: mix(a.width, b.width, p),
    height: mix(a.height, b.height, p),
    leg: mix(a.leg, b.leg, p),
    tip: mix(a.tip, b.tip, p),
    gap: mix(a.gap, b.gap, p),
  };
}

/** The bent part of the magnet, down to the gap above its tips. */
function archPath({ x, y, width, height, leg, tip, gap }: Magnet): string {
  const right = round(x + width);
  const outer = round(width / 2);
  const inner = round(width / 2 - leg);
  const middle = round(y + width / 2);
  const bottom = round(y + height - tip - gap);
  return (
    `M${round(x)} ${bottom}V${middle}A${outer} ${outer} 0 0 1 ${right} ${middle}V${bottom}` +
    `H${round(x + width - leg)}V${middle}A${inner} ${inner} 0 0 0 ${round(x + leg)} ${middle}V${bottom}z`
  );
}

/** Two blocks on the magnet's bottom row, as one path. */
function blocks(m: Magnet, left: { x: number; width: number }, right: { x: number; width: number }): string {
  const top = round(m.y + m.height - m.tip);
  const tip = round(m.tip);
  const block = (b: { x: number; width: number }) => {
    const width = round(b.width);
    return `M${round(b.x)} ${top}h${width}v${tip}h${-width}z`;
  };
  return block(left) + block(right);
}

/** What to draw at one moment of the opening. */
export interface LogoFrame {
  arch: string;
  legs: string;
  stone: string;
  letters: { path: string; x: number; opacity: number }[];
}

/**
 * The logo at moment `t`: 0 is the magnet, 1 is the whole word with the magnet as its "n". On the way the magnet
 * slides right and slims down, the letters appear behind it, and its stone splits onto its two tips.
 */
export function logoFrame(t: number, small: boolean): LogoFrame {
  const travel = easeInOut(clamp(t / 0.82));
  const split = easeOut(clamp((t - 0.56) / 0.3));
  const lastLetter = easeOut(clamp((t - 0.68) / 0.32));

  const m = mixMagnet(small ? SMALL_ICON : ICON, LETTER_N, travel);
  const leftLeg = { x: m.x, width: m.leg };
  const rightLeg = { x: m.x + m.width - m.leg, width: m.leg };
  const half = (m.width - 2 * m.leg - 2 * m.gap) / 2;
  const stoneX = m.x + m.leg + m.gap;

  return {
    arch: archPath(m),
    legs: blocks(m, leftLeg, rightLeg),
    stone: blocks(
      m,
      // The halves overlap by a hair, so no line shows between them.
      { x: mix(stoneX, leftLeg.x, split), width: mix(half + 0.02, m.leg, split) },
      { x: mix(stoneX + half, rightLeg.x, split), width: mix(half, m.leg, split) },
    ),
    letters: LETTERS.map(({ x, width, path, afterMagnet }) => {
      const passed = easeOut(clamp((m.x - x - width + 9) / 12)) * clamp(travel / 0.06);
      const shown = afterMagnet ? lastLetter : passed;
      return { path, x: round(x + (afterMagnet ? -9 : 5) * (1 - shown)), opacity: round(shown) };
    }),
  };
}
