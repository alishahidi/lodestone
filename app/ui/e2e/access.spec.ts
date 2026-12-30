import { expect, test, type Page } from "@playwright/test";
import { barriers, contrast, open, showTheme } from "./page";
import { screens } from "./screens";

/** Waits until the screen has its heading and nothing is being read, and then for the last movements. */
async function ready(page: Page) {
  await expect(page.locator("h1")).toHaveCount(1);
  await expect(page.locator("#main [aria-busy=true]")).toHaveCount(0);
  await page.waitForTimeout(500);
}

/** Goes through the screen with Tab, and says where the keyboard is not seen and what it cannot reach. */
async function byKeyboard(page: Page): Promise<string[]> {
  const out = new Set<string>();
  const count = await page.evaluate(() => {
    (document.activeElement as HTMLElement | null)?.blur();
    const can = [...document.querySelectorAll<HTMLElement>("a[href],button,input,select,textarea,summary,[tabindex='0']:not([role=tablist])")];
    const open = can.filter((el) => el.tabIndex >= 0 && !el.matches(":disabled") && el.checkVisibility());
    // Of a group of radio buttons only one is in the order.
    const left = open.filter((el) => !el.matches("input[type=radio]:not(:checked)"));
    left.forEach((el) => (el.dataset.unseen = ""));
    return left.length;
  });
  let ends = 0;
  for (let i = 0; i < Math.min(count + 8, 95); i++) {
    await page.keyboard.press("Tab");
    const said = await page.evaluate(() => {
      const el = document.activeElement as HTMLElement | null;
      if (!el || el === document.body) return null;
      delete el.dataset.unseen;
      const { outlineStyle, outlineWidth } = getComputedStyle(el);
      const box = el.getBoundingClientRect();
      const what = `<${el.tagName.toLowerCase()}> "${(el.textContent || el.getAttribute("aria-label") || "").trim().slice(0, 40)}"`;
      if (outlineStyle === "none" || parseFloat(outlineWidth) < 2) return `the focus is not seen: ${what} ${el.className}`;
      if (box.bottom <= 0 || box.top >= innerHeight || box.right <= 0 || box.left >= innerWidth) return `the focus is out of the window: ${what}`;
      return "";
    });
    // It begins where the focus was, so it can come around the end once.
    if (said === null && ++ends > 1) break;
    if (said) out.add(said);
  }
  const missed = await page.evaluate(() => [...document.querySelectorAll<HTMLElement>("[data-unseen]")].map((el) => `not reached with Tab: <${el.tagName.toLowerCase()}> "${(el.textContent || el.getAttribute("aria-label") || el.id).trim().slice(0, 40)}"`));
  return [...out, ...(count < 85 ? missed : [])];
}

for (const [name, route] of Object.entries(screens)) {
  test(`${name}: for a screen reader and the keyboard`, async ({ page }) => {
    await open(page, route);
    await ready(page);
    expect.soft(await barriers(page)).toEqual([]);
    expect.soft(await byKeyboard(page)).toEqual([]);
    // A window of 1280 px at 200 %.
    await page.setViewportSize({ width: 640, height: 410 });
    await page.waitForTimeout(300);
    expect.soft(await barriers(page)).toEqual([]);
  });
}

/** What opens over a screen. */
const opened: Record<string, [string, (page: Page) => Promise<void>]> = {
  "a task": ["/p/pr0004/board?task=task-32", async () => {}],
  "a task that needs a person": ["/p/pr0004/board?task=task-44", async () => {}],
  "add project": ["/w/ws0001/projects", (page) => page.getByRole("button", { name: "Add project" }).click()],
  "edit project": ["/p/pr0004/settings", (page) => page.getByRole("button", { name: "Edit project" }).click()],
  "delete project": ["/p/pr0004/settings", (page) => page.getByRole("button", { name: "Delete project" }).click()],
  "full autonomy": ["/p/pr0004/settings", (page) => page.getByRole("button", { name: "Full autonomy" }).click()],
  palette: ["/w/ws0001", (page) => page.keyboard.press("Control+k")],
  tray: ["/w/ws0001", (page) => page.getByRole("button", { name: /^Notifications/ }).click()],
  workspaces: ["/w/ws0001", (page) => page.getByRole("button", { name: /Switch workspace$/ }).click()],
  shortcuts: ["/w/ws0001", (page) => page.keyboard.press("Control+/")],
  "every way back": ["/w/ws0001/live", async (page) => {
    await page.getByRole("button", { name: "Checkpoints of BIL-32" }).click();
    await page.getByText("More", { exact: true }).click();
    await expect(page.getByRole("button", { name: "Fork a new attempt from here" })).toBeVisible();
  }],
  "a decision about a task": ["/p/pr0004/board?task=task-44", (page) => page.getByRole("dialog").getByRole("button", { name: /try again/i }).first().click()],
  "sessions of the user": ["/w/ws0001", async (page) => {
    await page.goto("/?mock=own#/w/ws0001/live");
    await expect(page.getByRole("region", { name: "Your own sessions" })).toContainText("no guard");
  }],
  "always allow": ["/w/ws0001", async (page) => {
    await page.goto("/?mock=ask#/w/ws0001/live");
    await page.getByRole("button", { name: /^Always allow/ }).first().click();
    await expect(page.getByRole("dialog")).toBeVisible();
  }],
};
for (const [name, [route, act]] of Object.entries(opened)) {
  test(`${name}: opened, for a screen reader and the eye`, async ({ page }) => {
    await open(page, route);
    await ready(page);
    await act(page);
    await page.waitForTimeout(500);
    expect.soft(await barriers(page)).toEqual([]);
    expect.soft(await contrast(page)).toEqual([]);
    await showTheme(page, "light");
    await page.waitForTimeout(400);
    expect.soft(await contrast(page)).toEqual([]);
  });
}

/** The animations that move something. A sign of work still fades in its place, so that nobody thinks the app hangs. */
const moving = (page: Page) =>
  page.evaluate(() => document.getAnimations().map((a) => (a as CSSAnimation).animationName ?? "a transition").filter((name) => name !== "breathe"));

test("nothing moves for somebody who asked for less motion", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  for (const route of ["/w/ws0001/live", "/p/pr0004/board?task=task-32", "/w/ws0001"]) {
    await open(page, route);
    await page.waitForTimeout(500);
    expect(await moving(page), route).toEqual([]);
  }
  await page.keyboard.press("Control+k");
  expect(await moving(page)).toEqual([]);
});

for (const wish of ["reduce", "no-preference"] as const) {
  test(`what loads never looks frozen (${wish})`, async ({ page }) => {
    await page.emulateMedia({ reducedMotion: wish });
    await page.goto("/?mock=slow#/w/ws0001/overview");
    const sign = page.locator("#main .skel").first();
    await expect(sign).toBeVisible();
    const looks = await sign.evaluate(async (el) => {
      const seen = new Set<string>();
      for (let i = 0; i < 6; i++) {
        seen.add(getComputedStyle(el).opacity);
        await new Promise((resolve) => setTimeout(resolve, 150));
      }
      return seen.size;
    });
    expect(looks).toBeGreaterThan(2);
  });
}

test("the user's own choice of motion counts more than the computer's", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await open(page, "/settings");
  const html = page.locator("html");
  await expect(html).toHaveAttribute("data-motion", "less");
  await page.getByRole("group", { name: "Motion" }).getByRole("button", { name: "Full" }).click();
  await expect(html).toHaveAttribute("data-motion", "full");
  await page.reload();
  await expect(html).toHaveAttribute("data-motion", "full");
});
