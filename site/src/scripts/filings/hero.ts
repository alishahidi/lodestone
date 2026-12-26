import { find, findAll } from "../dom";
import { drawLogo, LOGO_TOP, magnetAt } from "../logo";
import { isStill, onMotionChange } from "../motion";
import { clamp } from "../numbers";
import { polesOf, pullAt, scaleOf } from "./field";
import { loosely, type Needle, paintNeedles, sheet, turn } from "./needles";
import { type Box, boxOn, distanceTo, stage, wake } from "./stage";

const WAIT_MS = 650;
const OPENING_MS = 1500;
/** How far down the page may be when it opens, so that the logo is still seen. */
const NEAR_TOP = 200;

let moment = 1;

/** Whether the logo of the first view has opened into its word. */
export const isLogoOpen = (): boolean => moment >= 1;

/** A filing, and where it lies along the word when it lies in its place. */
interface WordNeedle extends Needle {
  along: number | null;
  shownAtFirst: number;
}

/** Whether a point of the logo's grid is in the place of the word. The ascenders of l, d and t stand above the others. */
function isInWord(x: number, y: number): boolean {
  const isAscender = (x > -2 && x < 8) || (x > 44 && x < 55) || (x > 95 && x < 107 && y > 6);
  return x > -2.5 && x < 178 && y > (isAscender ? 1.5 : 11.5) && y < 38.5;
}

/** The first view: the magnet moves through the filings and leaves the word behind. */
export function startHero(): void {
  const logo = find<SVGSVGElement>("[data-logo-hero]");
  const live = find("[data-live]");
  if (!logo) return;

  const scene = stage("hero", (canvas) => {
    let needles: WordNeedle[] = [];
    let box: Box = boxOn(canvas, logo);
    return {
      fit() {
        box = boxOn(canvas, logo);
        const scale = scaleOf(box);
        const panel = live && boxOn(canvas, live);
        const texts = findAll("[data-hero] [data-clear]").map((element) => boxOn(canvas, element));
        const shownAt = (x: number, y: number) => {
          if (panel && y > panel.top - 4 && x > panel.left - 4 && x < panel.right + 4) return 0;
          return Math.min(1, ...texts.map((text) => clamp((distanceTo(text, x, y) - 8) / 30)));
        };
        needles = sheet(canvas, clamp(canvas.width / 92, 11, 16), shownAt).map((needle) => {
          const x = (needle.x - box.left) / scale;
          const y = (needle.y - box.top) / scale + LOGO_TOP;
          return { ...needle, along: isInWord(x, y) ? x : null, shownAtFirst: needle.shown };
        });
      },
      move(seconds) {
        const magnet = magnetAt(moment);
        const poles = polesOf(magnet, box);
        const reach = 0.42 * Math.sqrt(magnet.width / 19);
        const afterLast = 1 - clamp((moment - 0.68) / 0.3);
        for (const needle of needles) {
          const { angle, strength, distance } = pullAt(poles, needle.x, needle.y);
          const pull = clamp(Math.sqrt(strength * 80) * reach * 2.3 - 0.06);
          turn(needle, loosely(needle, angle, 0.28 * (1 - pull)), pull, seconds);
          needle.isTinted = distance < magnet.width * scaleOf(box) * 0.95;
          if (needle.along === null) continue;
          // The filings in the place of the word go when the magnet has passed.
          const left = needle.along > 153 ? afterLast : clamp((needle.along - magnet.x - magnet.width) / 6 + 0.5);
          needle.shown = isLogoOpen() ? 0 : needle.shownAtFirst * left;
        }
      },
      paint() {
        paintNeedles(canvas, needles, 9);
      },
    };
  });

  let hasOpened = false;
  let start = 0;
  const open = (now: number) => {
    start ||= now + WAIT_MS;
    moment = isStill() ? 1 : clamp((now - start) / OPENING_MS);
    drawLogo(logo, moment);
    wake(scene, isLogoOpen() ? 2200 : 400);
    if (!isLogoOpen()) requestAnimationFrame(open);
  };
  /** Once for each visit: at the start, or when the visitor starts the motion. */
  const begin = () => {
    if (hasOpened || isStill() || scrollY >= NEAR_TOP) return;
    hasOpened = true;
    moment = 0;
    drawLogo(logo, moment);
    requestAnimationFrame(open);
  };
  onMotionChange(begin);
  begin();
}
