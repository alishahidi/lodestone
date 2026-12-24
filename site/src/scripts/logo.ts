import { logoFrame, type LogoFrame } from "../../../app/ui/src/components/logoFrame";
import { find, findAll } from "./dom";

export { WORD_WIDTH } from "../../../app/ui/src/components/logoFrame";

/** The top of the logo's drawing, on the grid of `logoFrame`. */
export const LOGO_TOP = 4;

/** Where the magnet of the logo is, on the grid of `logoFrame`. */
export interface Magnet {
  x: number;
  width: number;
  /** How thick a leg is. */
  leg: number;
  bottom: number;
}

/** Reads the place of the magnet from its two legs, which `logoFrame` draws as "M left top h leg v tip ...", twice. */
export function magnetOf({ legs }: Pick<LogoFrame, "legs">): Magnet {
  const [left, right] = [...legs.matchAll(/M([\d.-]+) ([\d.-]+)h([\d.-]+)v([\d.-]+)/g)].map((m) =>
    m.slice(1).map(Number),
  );
  const [x, top, leg, tip] = left ?? [];
  const lastLeg = right?.[0];
  if (x === undefined || top === undefined || leg === undefined || tip === undefined || lastLeg === undefined) {
    throw new Error("logoFrame.ts draws the legs of the magnet in another way now. Change magnetOf in logo.ts.");
  }
  return { x, width: lastLeg + leg - x, leg, bottom: top + tip };
}

/** The magnet at a moment of the opening: 0 is the magnet alone, 1 the whole word. */
export const magnetAt = (moment: number): Magnet => magnetOf(logoFrame(moment, false));

/** Draws a moment of the opening into a logo that is on the page. */
export function drawLogo(logo: SVGElement, moment: number): void {
  const frame = logoFrame(moment, false);
  find("[data-logo=arch]", logo)?.setAttribute("d", frame.arch);
  find("[data-logo=legs]", logo)?.setAttribute("d", frame.legs);
  find("[data-logo=stone]", logo)?.setAttribute("d", frame.stone);
  findAll("[data-logo=letter]", logo).forEach((letter, i) => {
    const at = frame.letters[i];
    if (!at) return;
    letter.setAttribute("transform", `translate(${at.x} 0)`);
    letter.setAttribute("opacity", String(at.opacity));
  });
}
