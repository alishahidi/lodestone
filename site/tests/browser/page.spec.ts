import AxeBuilder from "@axe-core/playwright";
import { calm, expect, type Page, scrollThrough, test } from "./support";

calm();

/** Texts that are too weak on what is really behind them. axe leaves some of these open. */
function weakTexts(): string[] {
  type Colour = [number, number, number, number];
  const pen = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  if (!pen) return ["no canvas"];
  const known = new Map<string, Colour>();
  const read = (css: string): Colour => {
    const old = known.get(css);
    if (old) return old;
    pen.clearRect(0, 0, 1, 1);
    pen.fillStyle = css;
    pen.fillRect(0, 0, 1, 1);
    const [r = 0, g = 0, b = 0, a = 0] = pen.getImageData(0, 0, 1, 1).data;
    known.set(css, [r, g, b, a / 255]);
    return [r, g, b, a / 255];
  };
  const over = ([r, g, b, a]: Colour, [x, y, z]: Colour): Colour => [
    r * a + x * (1 - a),
    g * a + y * (1 - a),
    b * a + z * (1 - a),
    1,
  ];
  const light = (colour: Colour) => {
    const [r = 0, g = 0, b = 0] = colour
      .slice(0, 3)
      .map((v) => (v / 255 <= 0.03928 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const weak = new Set<string>();
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    const text = walker.currentNode.textContent?.trim() ?? "";
    const element = walker.currentNode.parentElement;
    if (!text || !element || element.closest("script,style,[aria-disabled=true],:disabled,.sr,.skip")) continue;
    if (!element.checkVisibility({ opacityProperty: true, visibilityProperty: true })) continue;
    const grounds: Colour[] = [];
    for (let at: Element | null = element; at; at = at.parentElement) {
      const ground = read(getComputedStyle(at).backgroundColor);
      if (ground[3] > 0) grounds.push(ground);
      if (ground[3] === 1) break;
    }
    const ground = grounds.reduceRight((below, colour) => over(colour, below), [255, 255, 255, 1] as Colour);
    const style = getComputedStyle(element);
    const colour = over(read(element instanceof SVGElement ? style.fill : style.color), ground);
    const [low = 0, high = 0] = [light(colour), light(ground)].toSorted((a, b) => a - b);
    const size = parseFloat(style.fontSize);
    const isLarge = size >= 24 || (size >= 18.6 && Number(style.fontWeight) >= 700);
    const ratio = (high + 0.05) / (low + 0.05);
    if (ratio < (isLarge ? 3 : 4.5)) weak.add(`${ratio.toFixed(2)} "${text.slice(0, 40)}"`);
  }
  return [...weak];
}

const openAll = (page: Page) =>
  page.evaluate(() => {
    for (const details of document.querySelectorAll("details:not([data-menu])")) details.setAttribute("open", "");
  });

for (const state of ["nothing", "preview"] as const) {
  test(`${state}: nothing is wider than the window, and no errors`, async ({ visit }) => {
    const page = await visit(state);
    await scrollThrough(page);
    const tooWide = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
    expect(tooWide).toBeLessThanOrEqual(0);
  });

  test(`${state}: every text can be read (AA)`, async ({ visit }) => {
    const page = await visit(state);
    await openAll(page);
    expect(await page.evaluate(weakTexts)).toEqual([]);
    await page.click("[data-choice=theme] [data-value=dark]");
    await page.click("[data-palette-button]:visible");
    expect(await page.evaluate(weakTexts)).toEqual([]);
  });

  test(`${state}: axe finds nothing`, async ({ visit }) => {
    const page = await visit(state);
    await openAll(page);
    const { violations } = await new AxeBuilder({ page })
      .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"])
      .analyze();
    const found = violations.map(
      ({ id, nodes }) => `${id}: ${nodes.map(({ html }) => html.slice(0, 120)).join(" | ")}`,
    );
    expect(found).toEqual([]);
  });

  test(`${state}: headings, names, ids and links are in order`, async ({ visit }) => {
    const page = await visit(state);
    await openAll(page);
    const problems = await page.evaluate(() => {
      const all = (selector: string) => [...document.querySelectorAll<HTMLElement>(selector)];
      const found: string[] = [];
      let level = 0;
      for (const heading of all("h1,h2,h3,h4")) {
        const next = Number(heading.tagName.slice(1));
        if (next > level + 1) found.push(`skips a level: ${heading.textContent}`);
        level = next;
      }
      if (all("h1").length !== 1 || all("main").length !== 1) found.push("needs one h1 and one main");
      const ids = all("[id]").map(({ id }) => id);
      if (new Set(ids).size !== ids.length) found.push("the same id twice");
      for (const name of ["aria-controls", "aria-labelledby", "for"]) {
        for (const element of all(`[${name}]`)) {
          if (!document.getElementById(element.getAttribute(name) ?? "")) found.push(`${name} leads nowhere`);
        }
      }
      for (const link of all("a")) {
        const to = link.getAttribute("href") ?? "";
        if (!to || (to.startsWith("#") && !document.getElementById(to.slice(1)))) found.push(`dead: ${link.outerHTML}`);
      }
      for (const text of all("h2,h3,p,li,span:not([class])")) {
        if (text.checkVisibility() && !text.textContent.trim() && !text.childElementCount) found.push(text.outerHTML);
      }
      for (const target of all("button,summary,.cta,.links a")) {
        const { width, height } = target.getBoundingClientRect();
        if (target.checkVisibility() && Math.min(width, height) < 24) found.push(`small: ${target.outerHTML}`);
      }
      return found;
    });
    expect(problems).toEqual([]);
  });
}

test("every control is reached with the Tab key, is seen then, and shows it", async ({ visit }) => {
  const page = await visit();
  const problems: string[] = [];
  let count = 0;
  for (; count < 200; count++) {
    await page.keyboard.press("Tab");
    const at = await page.evaluate(() => {
      const element = document.activeElement;
      if (!element || element === document.body) return null;
      const framed = [element, element.closest("label"), element.closest(".find")].some(
        (frame) => frame && getComputedStyle(frame).outlineStyle !== "none",
      );
      const { top, bottom, width } = element.getBoundingClientRect();
      return { framed, seen: width > 0 && bottom > 0 && top < innerHeight, html: element.outerHTML.slice(0, 100) };
    });
    if (!at) break;
    if (!at.framed || !at.seen) problems.push(at.html);
  }
  expect(problems).toEqual([]);
  expect(count).toBeGreaterThan(40);
  expect(count).toBeLessThan(200);
});

test("the words of the page do not move when the fonts arrive", async ({ page, visit }) => {
  await page.addInitScript(() => {
    const seen = { shift: 0 };
    Object.assign(window, { seen });
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries() as (PerformanceEntry & { value: number })[]) seen.shift += entry.value;
    }).observe({ type: "layout-shift", buffered: true });
  });
  await page.route("**/*.woff2", async (route) => {
    await new Promise((done) => setTimeout(done, 400));
    await route.continue();
  });
  await visit();
  await page.waitForTimeout(300);
  const shift = await page.evaluate(() => (window as unknown as { seen: { shift: number } }).seen.shift);
  expect(shift).toBeLessThan(0.02);
});

test.describe("without scripts", () => {
  test.use({ javaScriptEnabled: false });

  test("the page still says everything", async ({ page, visit }) => {
    page.on("console", () => undefined);
    await visit("preview");
    await expect(page.locator("h1")).toBeVisible();
    await expect(page.locator("main > section")).toHaveCount(15);
    await expect(page.getByText("Fix the rate when an invoice is issued").first()).toBeVisible();
    await expect(page.locator("[data-copy]").first()).toBeHidden();
    await expect(page.locator("[data-motion]")).toBeHidden();
    await expect(page.locator("#start .cta").first()).toBeVisible();
  });
});

test("no piece is wider than its box, at any width of the window", async ({ page, viewport, visit }) => {
  test.skip(viewport?.width !== 1280, "It goes through the widths itself.");
  await visit("preview");
  const problems: string[] = [];
  for (let width = 320; width <= 1400; width += 20) {
    await page.setViewportSize({ width, height: 800 });
    const wide = await page.evaluate(() =>
      [...document.querySelectorAll(".cut, .cmd")].flatMap((piece) => {
        const edge = piece.getBoundingClientRect().right + 1;
        return [...piece.querySelectorAll("*")]
          .filter((part) => part.checkVisibility() && !part.closest("pre, svg, .sr, .panes"))
          .filter((part) => part.getBoundingClientRect().right > edge)
          .map((part) => `${piece.getAttribute("aria-label") ?? "a command"}: ${part.textContent.trim().slice(0, 30)}`);
      }),
    );
    problems.push(...wide.map((text) => `${width}: ${text}`));
  }
  expect(problems).toEqual([]);
});
