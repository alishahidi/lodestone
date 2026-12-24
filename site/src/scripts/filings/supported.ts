import { find, findAll } from "../dom";
import { clamp, smooth } from "../numbers";
import { type Needle, paintNeedles, sheet, turn } from "./needles";
import { boxOn, distanceTo, stage } from "./stage";

/** What is supported: in line around what works now, loose around what comes later. */
export function startSupported(): void {
  const title = find("[data-supported-title]");
  const now = findAll("[data-supported=now]").at(-1);
  const all = findAll("[data-supported]");
  const last = all.at(-1);
  if (!title || !now || !last) return;
  stage("supported", (canvas) => {
    let needles: Needle[] = [];
    let begin = 0;
    let end = 1;
    return {
      fit() {
        const boxes = [title, ...all].map((element) => boxOn(canvas, element));
        begin = boxOn(canvas, now).bottom;
        end = boxOn(canvas, last).bottom;
        const shownAt = (x: number, y: number) =>
          0.8 * Math.min(1, ...boxes.map((box) => clamp((distanceTo(box, x, y) - 5) / 16)));
        needles = sheet(canvas, clamp(canvas.width / 88, 13, 17), shownAt);
      },
      move(seconds) {
        for (const needle of needles) {
          const looseness = smooth(clamp((needle.y - begin) / (end - begin)));
          const home = needle.home > 1.57 ? needle.home - Math.PI : needle.home;
          turn(needle, home * looseness, 0.62 - looseness * 0.42, seconds);
        }
      },
      paint() {
        paintNeedles(canvas, needles, 8.5);
      },
    };
  });
}
