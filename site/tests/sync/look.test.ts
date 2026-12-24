import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { logoFrame, WORD_WIDTH } from "../../../app/ui/src/components/logoFrame";
import { paletteOf } from "../../src/lib/palette";
import { magnetAt } from "../../src/scripts/logo";
import { appFile } from "../support/app";

const own = (file: string) => readFileSync(new URL(`../../${file}`, import.meta.url), "utf8");
/** A picture is the same with "7.6" and with "7.600". */
const shortNumbers = (text: string) => text.replaceAll(/(\.\d*?)0+(?=\D)/g, "$1");
const signsOf = (css: string, sign: string) =>
  [...css.matchAll(new RegExp(`((?:\\.st-\\w+,?\\s*)+)\\{[^}]*?--${sign}:\\s*(url\\("[^"]*"\\))`, "g"))].flatMap(
    ([, names = "", picture = ""]) =>
      [...names.matchAll(/\.(st-\w+)/g)].map(([, name = ""]) => [name, shortNumbers(picture)] as const),
  );

describe("the look that the examples take from the app", () => {
  it("each sign is drawn as in the app", () => {
    const file = "app/ui/src/styles/components.css";
    const inApp = new Map(signsOf(appFile(file) ?? "", "g"));
    const onPage = signsOf(own("src/components/app/Status.astro"), "sign");
    expect(onPage.length).toBeGreaterThan(6);
    for (const [name, picture] of onPage) {
      const message = `The sign .${name} in site/src/components/app/Status.astro is not the one of ${file}`;
      expect(inApp.get(name), message).toBe(picture);
    }
  });

  it("each sign has its colour from the app", () => {
    const colours = (css: string, name: string) =>
      new Map(
        [...css.matchAll(new RegExp(`((?:\\.st-\\w+,?\\s*)+)\\{[^}]*?--${name}:\\s*(var\\(--\\w+\\))`, "g"))].flatMap(
          ([, signs = "", colour = ""]) => [...signs.matchAll(/st-\w+/g)].map(([sign]) => [sign, colour] as const),
        ),
      );
    const inApp = colours(appFile("app/ui/src/styles/components.css") ?? "", "c");
    const onPage = colours(own("src/components/app/Status.astro"), "colour");
    expect(onPage.size).toBeGreaterThan(6);
    for (const [sign, colour] of onPage) expect(inApp.get(sign), `The colour of .${sign}`).toBe(colour);
  });

  it.each([".dark", ".light"])("%s has every colour that the pieces use", (theme) => {
    const colours = paletteOf(appFile("app/ui/src/styles/tokens.css") ?? "", theme);
    const names =
      "bg raise over sunk line line2 fg fg2 fg3 acc fill onfill sel add del run verify done failed todo human ready blocked warnbg";
    for (const name of names.split(" ")) {
      expect(colours[name], `tokens.css has no --${name} in ${theme}`).toMatch(/^#[0-9a-f]{6}$/i);
    }
  });

  it("the icon in the browser's tab is the app's", () => {
    expect(own("public/favicon.svg")).toBe(appFile("docs/design/logo/favicon.svg"));
  });

  it("the filings follow the magnet as logoFrame.ts moves it", () => {
    const moments = Array.from({ length: 41 }, (_, i) => i / 40);
    for (const moment of moments) {
      const { x, width, leg, bottom } = magnetAt(moment);
      const { arch, stone } = logoFrame(moment, false);
      expect(leg).toBeGreaterThan(0);
      expect(width).toBeGreaterThan(2 * leg);
      expect(arch).toContain(`M${x} `);
      expect(stone).not.toBe("");
      expect(bottom).toBeGreaterThan(20);
      expect(x + width).toBeLessThanOrEqual(WORD_WIDTH + 1);
    }
  });
});
