import { expect, test, type Locator, type Page } from "@playwright/test";
import { contrast, cut, showTheme } from "./page";
import { screens } from "./screens";

/** Screens that read nothing but what the frame has, or that say nothing until the user asks. */
const readsNothing = new Set(["workspaces", "setup", "settings", "debug", "workspace task"]);

const problems = new WeakMap<Page, string[]>();
test.beforeEach(({ page }) => {
  const seen: string[] = [];
  problems.set(page, seen);
  page.on("pageerror", (e) => seen.push(`error: ${e.message}`));
  page.on("console", (m) => m.type() === "error" && seen.push(`console: ${m.text().slice(0, 300)}`));
});

async function show(page: Page, mode: string, route: string, size = { width: 1280, height: 820 }) {
  await page.setViewportSize(size);
  await page.goto(`/?mock=${mode}#${route}`);
  // The code of a screen is loaded when it is opened, and on a slow computer that takes longer than the wait below.
  await expect(page.locator("#main")).toHaveText(/\S/, { useInnerText: true });
  // Long enough for what comes after the first answer.
  await page.waitForTimeout(mode === "slow" ? 300 : 550);
}

/** The screen is there, can be read, and nothing in it broke. */
async function isWhole(page: Page) {
  expect.soft(problems.get(page)).toEqual([]);
  expect.soft((await page.locator("#main").innerText()).trim()).not.toBe("");
  expect.soft(await cut(page)).toEqual([]);
  const bar = page.locator(".statusline");
  expect.soft(await bar.evaluate((b) => b.scrollWidth - b.clientWidth), "the line below sticks out").toBe(0);
  expect.soft(await contrast(page)).toEqual([]);
}

for (const [name, route] of Object.entries(screens)) {
  test(`${name}: with much, long, Persian and no data`, async ({ page }) => {
    for (const mode of ["many", "long", "setup", "persian"]) {
      await test.step(mode, async () => {
        await show(page, mode, route);
        await isWhole(page);
      });
    }
    await test.step("long, in a small window", async () => {
      await show(page, "long", route, { width: 640, height: 410 });
      await showTheme(page, "light");
      // The colours fade over.
      await page.waitForTimeout(400);
      await isWhole(page);
    });
  });

  test(`${name}: while it is read, and when that fails`, async ({ page }) => {
    await show(page, "slow", route);
    await isWhole(page);
    if (!readsNothing.has(name)) {
      await expect.soft(page.locator("#main").getByRole("status").first()).toBeAttached();
      // It is drawn too: grey, in the form of what comes.
      await expect.soft(page.locator("#main .skel").first()).toBeVisible();
    }
    await show(page, "fail", route);
    await isWhole(page);
    if (readsNothing.has(name)) return;
    const alert = page.locator("#main").getByRole("alert").first();
    await expect.soft(alert).toContainText("The database is locked");
    await expect.soft(page.locator("#main").getByRole("button", { name: "Try again" }).first()).toBeVisible();
  });
}

/** The same screens for a project or a workspace that has nothing yet. */
const at = (id: string) => Object.entries(screens).map(([name, route]) => [name, route.replace(/ws0001|pr0004/, id)] as const);
const inGroups = <T,>(all: T[], size: number) => Array.from({ length: Math.ceil(all.length / size) }, (_, i) => all.slice(i * size, (i + 1) * size));
const ofProject = at("pr0012").filter(([, route]) => route.startsWith("/p/"));
const ofWorkspace = at("ws0003").filter(([, route]) => route.startsWith("/w/"));

for (const [i, group] of inGroups([...ofProject, ...ofWorkspace], 6).entries()) {
  test(`screens of a project or workspace without anything, part ${i + 1}`, async ({ page }) => {
    for (const [name, route] of group) {
      await test.step(name, async () => {
        await show(page, "none", route);
        await isWhole(page);
        await expect.soft(page.locator("#main").getByRole("alert")).toHaveCount(0);
      });
    }
  });
}

for (const [i, group] of inGroups(at("zz9999").filter(([, route]) => route.includes("zz9999")), 6).entries()) {
  test(`an address of something that is gone, part ${i + 1}`, async ({ page }) => {
    for (const [name, route] of group) {
      await test.step(name, async () => {
        await show(page, "none", route);
        await isWhole(page);
        if (route.startsWith("/p/")) await expect.soft(page.locator("#main").getByRole("alert")).toContainText("no longer exists");
      });
    }
  });
}

test("in a small window everything of the frame can be reached, and tables scroll with the keyboard", async ({ page }) => {
  await show(page, "long", "/w/ws0001/projects", { width: 640, height: 410 });
  const nav = page.getByRole("navigation", { name: "Main" });
  await nav.hover();
  await page.mouse.wheel(0, 2000);
  await nav.getByRole("link", { name: "Settings" }).click({ timeout: 2000 });
  await expect(page).toHaveURL(/#\/settings$/);
  await page.goBack();
  const table = page.getByRole("region", { name: "Projects, scrolls sideways" });
  await table.focus();
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => table.evaluate((t) => t.scrollLeft)).toBeGreaterThan(0);
  // The strip of icons opens, and that is not remembered.
  await page.getByRole("button", { name: "Lodestone, expand sidebar" }).click();
  await expect(nav.getByRole("button", { name: "Collapse", exact: true })).toBeVisible();
  await page.setViewportSize({ width: 1280, height: 820 });
  await page.reload();
  await expect(nav.getByRole("button", { name: "Collapse", exact: true })).toBeVisible();
  await expect(page.getByRole("region", { name: /scrolls sideways/ })).toHaveCount(0);
});

test("a text that is cut shows all of itself under the pointer", async ({ page }) => {
  await show(page, "long", "/w/ws0001/library/apply", { width: 1024, height: 700 });
  const name = page.locator("#main").getByText(/^billing-api-with-a-very-long/).first();
  await expect(name).not.toHaveAttribute("title");
  await name.hover();
  await expect(name).toHaveAttribute("title", /without-thinking$/);
});

test("the first start, with nothing at all", async ({ page }) => {
  for (const route of ["/", "/workspaces", "/setup", "/settings", "/debug"]) {
    await show(page, "empty", route);
    await isWhole(page);
  }
});

test("a list to choose from stays in the window, also at its edge and in a dialog", async ({ page }) => {
  const isInside = async () => {
    const list = page.locator(".pop:not([data-picture])");
    await expect(list).toBeVisible();
    const { x, y, width, height } = (await list.boundingBox())!;
    const view = page.viewportSize()!;
    expect([x >= 0, y >= 0, x + width <= view.width, y + height <= view.height]).toEqual([true, true, true, true]);
    await page.keyboard.press("Escape");
    await expect(list).toHaveCount(0);
  };
  await show(page, "many", "/p/pr0004/settings", { width: 640, height: 410 });
  const last = page.locator("#main").getByRole("combobox").last();
  await last.evaluate((el) => el.scrollIntoView({ block: "end" }));
  await last.click();
  await isInside();
  await show(page, "long", "/w/ws0001/links", { width: 640, height: 410 });
  await page.getByRole("button", { name: "Add link" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("On which project").click();
  await isInside();
  await expect(dialog).toBeVisible();
});

test("Persian words are read from the right, and keys and what is around them stay as they are", async ({ page }) => {
  const direction = (el: Element) => getComputedStyle(el).direction;
  await show(page, "persian", "/p/pr0004");
  const words = "چرا آزمون واحد در شاخهٔ feat/login رد می‌شود؟";
  await page.getByRole("textbox", { name: /What do you want to/ }).fill(words);
  await page.keyboard.press("Enter");
  const said = page.locator("#main").getByText(words).first();
  await expect(said).toBeVisible();
  expect(await said.evaluate(direction)).toBe("rtl");
  await isWhole(page);
  await show(page, "persian", "/w/ws0001/inbox");
  await page.getByRole("button", { name: /^Message from shared-lib, waits for a task/ }).click();
  const title = page.getByRole("region", { name: "Message from shared-lib to billing-api" }).locator("bdi").first();
  expect(await title.evaluate(direction)).toBe("rtl");
  expect(await title.evaluate((el) => getComputedStyle(el.parentElement!).direction)).toBe("ltr");
});

test("in a small window nothing that is needed is pushed out of its place", async ({ page }) => {
  const isInside = async (what: Locator, around: Locator) => {
    await expect(what).toBeVisible();
    const [a, b] = [(await what.boundingBox())!, (await around.boundingBox())!];
    return a.x >= b.x - 1 && a.x + a.width <= b.x + b.width + 1;
  };
  await page.setViewportSize({ width: 960, height: 600 });
  // A long name leaves room for the status and the button beside it.
  await page.goto("/?mock=long#/p/pr0004");
  const head = page.locator(".placehead > span").first();
  expect.soft(await isInside(page.getByRole("button", { name: "Copy the path" }), head)).toBe(true);
  // What failed is said completely, also in the sidebar.
  await page.goto("/?mock=fail#/w/ws0001");
  await page.reload();
  const projects = page.getByRole("button", { name: "Projects could not be read" });
  expect.soft(await projects.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
  // A count stays in one line beside a long title.
  await page.goto("/?mock=persian#/p/pr0004/roadmap");
  await page.reload();
  const count = page.getByText("29 of 29");
  expect((await count.boundingBox())!.height).toBeLessThan(24);
});
