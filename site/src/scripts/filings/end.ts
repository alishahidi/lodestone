import { find } from "../dom";
import { drawLogo, magnetAt } from "../logo";
import { isStill, onMotionChange } from "../motion";
import { clamp } from "../numbers";
import { polesOf, pullAt } from "./field";
import { loosely, type Needle, paintNeedles, sheet, turn } from "./needles";
import { type Box, boxOn, distanceTo, stage, wake } from "./stage";

/** The end of the page: the word opens while the page is scrolled, and the filings gather around its magnet. */
export function startEnd(): void {
  const logo = find<SVGSVGElement>("[data-logo-end]");
  const words = find("[data-end-words]");
  if (!logo || !words) return;
  let moment = 1;

  const scene = stage("end", (canvas) => {
    let needles: Needle[] = [];
    let box: Box = boxOn(canvas, logo);
    return {
      fit() {
        box = boxOn(canvas, logo);
        const text = boxOn(canvas, words);
        needles = sheet(canvas, clamp(canvas.width / 90, 12, 17), (x, y) => {
          const isInLogo = x > box.left - 12 && x < box.right + 12 && y > box.top - 6 && y < box.bottom + 6;
          if (isInLogo) return 0;
          return Math.min(clamp((canvas.height - y) / 60), clamp((distanceTo(text, x, y) - 8) / 26));
        });
      },
      move(seconds) {
        const poles = polesOf(magnetAt(moment), box);
        for (const needle of needles) {
          const { angle, strength } = pullAt(poles, needle.x, needle.y);
          const pull = clamp(Math.sqrt(strength * 80) - 0.05) * 0.85;
          turn(needle, loosely(needle, angle, 0.3 * (1 - pull)), pull, seconds);
        }
      },
      paint() {
        paintNeedles(canvas, needles, 9);
      },
    };
  });

  const opened = () => {
    const { top } = logo.getBoundingClientRect();
    const left = document.documentElement.scrollHeight - innerHeight - scrollY;
    if (isStill() || left < 8) return 1;
    // It is open before the page ends, also where little is left to scroll.
    const way = Math.max(40, Math.min(innerHeight * 0.5, left + innerHeight * 0.9 - top));
    return clamp((innerHeight * 0.94 - top) / way);
  };
  let shown = -1;
  const follow = () => {
    moment = opened();
    if (moment === shown) return;
    shown = moment;
    drawLogo(logo, moment);
    wake(scene, 2200);
  };
  addEventListener("scroll", follow, { passive: true });
  addEventListener("resize", follow);
  onMotionChange(follow);
  follow();
}
