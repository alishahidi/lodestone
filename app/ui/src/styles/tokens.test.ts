// @vitest-environment node
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

// The real stylesheet, so a colour change that breaks contrast fails here.
const css = readFileSync(fileURLToPath(new URL("./tokens.css", import.meta.url)), "utf8");

function palette(selector: string): Record<string, string> {
  const start = css.indexOf(`${selector} {`);
  if (start < 0) throw new Error(`no ${selector} block`);
  const body = css.slice(start, css.indexOf("}", start));
  return Object.fromEntries([...body.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6})/gi)].map((m) => [m[1], m[2]]));
}

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const v = parseInt(hex.slice(i, i + 2), 16) / 255;
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG 2 contrast ratio. */
function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
}

const texts = ["fg", "fg2", "fg3", "acc", "todo", "ready", "run", "verify", "done", "failed", "blocked", "human", "skipped"];
const backgrounds = ["bg", "sunk", "raise", "over", "sel", "warnbg", "add", "del"];

describe("contrast", () => {
  it("knows the formula", () => {
    expect(contrast("#000000", "#ffffff")).toBeCloseTo(21, 5);
  });

  for (const [theme, selector] of [
    ["dark", ".dark"],
    ["light", ".light"],
  ] as const) {
    it(`every text colour passes AA on every background in ${theme}`, () => {
      const p = palette(selector);
      const misses: string[] = [];
      for (const t of texts)
        for (const b of backgrounds) {
          const fg = p[t];
          const bg = p[b];
          if (!fg || !bg) throw new Error(`missing --${t} or --${b} in ${theme}`);
          const ratio = contrast(fg, bg);
          if (ratio < 4.5) misses.push(`${t} on ${b}: ${ratio.toFixed(2)}`);
        }
      const fill = p.fill;
      const onfill = p.onfill;
      if (!fill || !onfill) throw new Error(`missing --fill or --onfill in ${theme}`);
      if (contrast(onfill, fill) < 4.5) misses.push("onfill on fill");
      expect(misses).toEqual([]);
    });
  }
});
