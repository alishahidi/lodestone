import { expect, test, type Page } from "@playwright/test";
import { choose, size, take } from "./page";

// What only a real browser can show: sizes, scrolling, focus and motion. Runs on the mock backend.

async function open(page: Page, route: string, size = { width: 1280, height: 820 }) {
  await page.setViewportSize(size);
  await page.addInitScript(() => localStorage.setItem("lodestone.lastWorkspace", "ws0001"));
  await page.goto(`/#${route}`);
}

async function addWorkspace(page: Page, name: string) {
  await page.getByRole("button", { name: "New workspace" }).click();
  await page.getByLabel("Name", { exact: true }).fill(name);
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog")).toBeHidden();
}

/** How far the content of an element sticks out of it sideways. */
const overflow = (page: Page, selector: string) =>
  page.locator(selector).evaluate((el) => el.scrollWidth - el.clientWidth);

test("the smallest window shows the whole frame", async ({ page }) => {
  await open(page, "/w/ws0001", { width: 960, height: 600 });
  // The project comes a moment later, and takes its room from the rest.
  await expect(page.getByRole("navigation", { name: "Main" }).getByRole("combobox", { name: "Project" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Collapse", exact: true })).toBeInViewport({ ratio: 1 });
  expect(await page.evaluate(() => document.documentElement.scrollHeight - innerHeight)).toBeLessThanOrEqual(0);
});

test("limits keep their gauges and stay in their column in a small window", async ({ page }) => {
  for (const route of ["/p/pr0004/budget", "/w/ws0001/budget"]) {
    await open(page, route, { width: 1024, height: 700 });
    const rows = page.getByRole("region", { name: /^Limits/ }).getByRole("listitem");
    await expect(rows.first()).toBeVisible();
    for (const row of await rows.all()) expect(await row.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
    expect((await rows.first().getByRole("meter").boundingBox())?.width).toBeGreaterThanOrEqual(40);
  }
});

test("a dialog scrolls when the window is shorter than it", async ({ page }) => {
  await open(page, "/w/ws0001/overview", { width: 640, height: 410 }); // 1280x820 at 200% zoom
  await page.getByRole("button", { name: "Add project" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.hover();
  await page.mouse.wheel(0, 1000);
  await expect(dialog.getByRole("button", { name: "Add project" })).toBeInViewport({ ratio: 1 });
});

test("a long workspace menu stays on the screen", async ({ page }) => {
  await open(page, "/workspaces", { width: 960, height: 600 });
  await expect(page.getByRole("table")).toBeVisible();
  await page.evaluate(async () => {
    const tauri = (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, args: object) => Promise<unknown> } })
      .__TAURI_INTERNALS__;
    await Promise.all(
      Array.from({ length: 30 }, (_, i) => tauri.invoke("workspace_create", { name: `Team ${i}`, description: "" })),
    );
  });
  await addWorkspace(page, "Zed");
  await page.getByRole("button", { name: /Switch workspace/ }).click();
  const box = await page.getByRole("menu").boundingBox();
  expect((box?.y ?? 0) + (box?.height ?? 0)).toBeLessThanOrEqual(600);
  await page.keyboard.press("End");
  await expect(page.getByRole("menuitem", { name: "All workspaces" })).toBeInViewport({ ratio: 1 });
});

test("the longest name stays inside dialogs and screens", async ({ page }) => {
  await open(page, "/workspaces");
  const name = "w".repeat(120);
  await addWorkspace(page, `${name}too long`);
  await page.getByRole("button", { name: `Delete ${name}`, exact: true }).click();
  expect(await overflow(page, "[role=dialog]")).toBeLessThanOrEqual(0);
  await page.keyboard.press("Escape");
  await page.setViewportSize({ width: 960, height: 600 });
  await page.getByRole("table").getByRole("link", { name }).click();
  await expect(page.getByText(/has no projects yet/)).toBeVisible();
  expect(await overflow(page, "#main")).toBeLessThanOrEqual(0);
});

test("focus is never lost when a dialog closes", async ({ page }) => {
  await open(page, "/workspaces");
  const opener = page.getByRole("button", { name: "New workspace" });
  await opener.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByLabel("Name", { exact: true })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(opener).toBeFocused();
  await addWorkspace(page, "Zed");
  await expect(opener).toBeFocused();

  // The button that opened these is gone afterwards: focus moves to the start of the screen.
  const main = page.locator("#main");
  await page.getByRole("button", { name: "Delete Zed" }).click();
  await page.keyboard.type("Zed");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(main).toBeFocused();
  await page.goto("/#/p/pr0004/settings");
  await page.getByRole("button", { name: "Delete project" }).click();
  await page.keyboard.type("billing-api");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/#\/w\/ws0001$/);
  await expect(main).toBeFocused();
});

test("a new task prefix shows in the activity", async ({ page }) => {
  await open(page, "/p/pr0004");
  // Both in the activity and among the tasks that run.
  await expect(page.getByText("BIL-32")).toHaveCount(2);
  const opener = page.getByRole("button", { name: "Edit project" });
  const tab = async (name: string) => {
    await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Project", exact: true }).click();
    await page.getByRole("tab", { name }).click();
  };
  await tab("Settings");
  await opener.click();
  await page.getByLabel("Task prefix").fill("web");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toContainText("web-app already uses");
  await page.getByLabel("Task prefix").fill("pay");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(opener).toBeFocused();
  await tab("Overview");
  await expect(page.getByText("PAY-32")).toHaveCount(2);

  // The longest key pushes the text aside instead of covering it.
  await tab("Settings");
  await opener.click();
  await page.getByLabel("Task prefix").fill("WWWWWWWW");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog")).toBeHidden();
  await tab("Overview");
  const row = page.getByRole("listitem").filter({ hasText: "now in progress" });
  const key = await row.getByText("WWWWWWWW-32").boundingBox();
  const text = await row.getByText("now in progress").boundingBox();
  expect((key?.x ?? 0) + (key?.width ?? 0)).toBeLessThan(text?.x ?? 0);
});

test("the keyboard alone sizes a request, and focus is never lost", async ({ page }) => {
  await open(page, "/p/pr0004/plan");
  const box = page.getByRole("textbox", { name: /What do you want to build/ });
  await box.fill("Bill in many currencies");
  /** Goes on with Tab. What it looks for is never far. */
  const tabTo = async (name: string) => {
    const wanted = page.getByRole("button", { name });
    for (let i = 0; i < 4 && !(await wanted.evaluate((el) => el === document.activeElement)); i++) await page.keyboard.press("Tab");
    await expect(wanted).toBeFocused();
  };
  await tabTo("Other ways"); // The first of them is the plan
  await page.keyboard.press("Enter");
  await expect(page.getByRole("menuitem", { name: /^Size this request/ })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("tab", { name: "Plan" })).toHaveAttribute("aria-selected", "true");
  await expect(box).toBeFocused();
  await tabTo("Cancel");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Other ways" })).toBeEnabled();
  await expect(box).toBeFocused();

  await tabTo("Other ways");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("menuitem", { name: /^Size this request/ })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("radio", { name: /Large/ })).toBeChecked();
  await expect(box).toBeFocused();
  await tabTo("Attach");
  await page.keyboard.press("Tab");
  await page.keyboard.press("ArrowUp");
  await expect(page.getByRole("radio", { name: /Medium/ })).toBeChecked();
  await expect(page.getByRole("radio", { name: /Medium/ })).toBeFocused();

  // On to the questions and back.
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("radio", { name: /Large/ })).toBeChecked();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Cancel" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Five questions before planning" })).toBeFocused();
  // They come when they are written. Until then Tab goes past them.
  await expect(page.getByRole("radio", { name: "Any ISO 4217 code" })).toBeEnabled();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Space");
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("radio", { name: "Any ISO 4217 code" })).toBeChecked();
  await expect(page.getByRole("main").getByRole("status")).toHaveText("1 of 5 answered");
  await page.getByRole("button", { name: "Back" }).press("Enter");
  await expect(box).toBeFocused();

  // On to the plan, and an edit of a document.
  await page.getByRole("button", { name: "Continue to questions" }).press("Enter");
  await page.getByRole("button", { name: "Write the plan with sensible defaults" }).press("Enter");
  await expect(page.getByRole("button", { name: "Back" })).toBeFocused();
  await expect(page.getByRole("heading", { name: "The plan", exact: true })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("tab", { name: "PRD.md" })).toBeFocused();
  await page.getByRole("button", { name: "Edit", exact: true }).press("Enter");
  await page.getByRole("textbox", { name: "PRD.md" }).fill("# Short");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(page.getByText("Version 2")).toBeVisible();
  await expect(page.getByRole("textbox", { name: "PRD.md" })).toBeFocused();

  // The roadmap follows the edit. Its button goes, and so does "Cancel": the focus stays in the panel.
  const back = page.getByRole("button", { name: "Back to questions" });
  await page.getByRole("button", { name: "Write the roadmap again" }).press("Enter");
  await expect(back).toBeFocused();
  await page.getByRole("button", { name: "Cancel" }).press("Enter");
  await expect(page.getByRole("button", { name: "Write the roadmap again" })).toBeVisible();
  await expect(back).toBeFocused();
  // Then the plan becomes tasks, numbered on from the last one.
  await page.getByRole("button", { name: "Write the roadmap again" }).press("Enter");
  // A running project would take the tasks at once, so it is paused first.
  await page.getByRole("button", { name: "Pause project" }).press("Enter");
  await page.getByRole("button", { name: "Approve only" }).press("Enter");
  await expect(page.getByRole("heading", { name: "Work is paused" })).toBeFocused();
  await expect(page.getByText("BIL-49")).toBeVisible();
  await page.getByRole("tab", { name: "Overview" }).click();
  await expect(page.getByText("approved, 9 tasks")).toBeVisible();
  await expect(page.getByText("31 of 57")).toBeVisible();
});

test("a table in a document shows its whole text", async ({ page }) => {
  await open(page, "/p/pr0004/plan", { width: 1024, height: 700 });
  await page.getByRole("textbox", { name: /What do you want to build/ }).fill("Bill in many currencies");
  await size(page);
  await page.getByRole("button", { name: "Continue to questions" }).click();
  await page.getByRole("button", { name: /Write the plan/ }).click();
  await page.getByRole("tab", { name: "ARCHITECTURE.md" }).click();
  const cut = await page
    .getByRole("tabpanel", { name: "ARCHITECTURE.md" })
    .locator("td")
    .evaluateAll((cells) => cells.filter((cell) => cell.scrollWidth > cell.clientWidth).map((cell) => cell.textContent));
  expect(cut).toEqual([]);
  expect(await overflow(page, "#main")).toBeLessThanOrEqual(0);
});

test("nothing slides when the user turned motion off", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await open(page, "/w/ws0001");
  await page.getByRole("button", { name: "Collapse", exact: true }).waitFor();
  const width = await page.evaluate(async () => {
    const side = document.querySelector<HTMLElement>("nav.side");
    side?.querySelector<HTMLElement>(".logobtn")?.click();
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    return side?.getBoundingClientRect().width;
  });
  expect(width).toBe(48);
});

test("the focus stays when questions are asked and a plan is stopped", async ({ page }) => {
  await open(page, "/p/pr0004/plan");
  const request = page.getByRole("textbox", { name: /What do you want to build/ });
  await request.fill("Bill in many currencies");
  await size(page);
  await page.getByRole("button", { name: "Continue to questions" }).press("Enter");
  await expect(request).toBeFocused();
  await page.getByRole("button", { name: /Write the plan/ }).press("Enter");
  await page.getByRole("button", { name: "Cancel" }).press("Enter");
  await expect(page.getByRole("button", { name: /Write the plan/ })).toBeVisible();
  await expect(page.getByRole("button", { name: "Back", exact: true })).toBeFocused();
});

test("what is typed is still there after the window is loaded again", async ({ page }) => {
  await open(page, "/p/pr0004/plan");
  const request = page.getByRole("textbox", { name: /What do you want to build/ });
  await request.fill("Bill in many currencies");
  await page.reload();
  await expect(request).toHaveValue("Bill in many currencies");
});

test("at twice the text size nothing makes the page scroll sideways", async ({ page }) => {
  await open(page, "/p/pr0004/plan", { width: 640, height: 410 });
  await expect(page.getByRole("tab", { name: "Settings" })).toBeAttached();
  await page.getByRole("textbox", { name: /What do you want to build/ }).fill("Bill in many currencies");
  await size(page);
  await expect(page.getByRole("radio", { name: /Large/ })).toBeVisible();
  const wider = await page.locator("#main").evaluate((main) => main.scrollWidth - main.clientWidth);
  expect(wider).toBe(0);
});

test("the keyboard alone trusts a project, starts it, pauses it and stops it", async ({ page }) => {
  await page.goto("/?mock=working#/p/pr0004/plan");
  await page.getByRole("textbox", { name: /What do you want to build/ }).fill("Bill in many currencies");
  await size(page, "Enter");
  await page.getByRole("radio", { name: /Medium/ }).click();
  await page.getByRole("button", { name: "Draft the tasks" }).press("Enter");
  const go = page.getByRole("button", { name: "Approve and start" });
  await go.press("Enter");
  await expect(page.getByRole("dialog", { name: "Do you trust billing-api?" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(go).toBeFocused();

  await go.press("Enter");
  await page.getByRole("button", { name: "Trust and run" }).press("Enter");
  await expect(page.getByRole("heading", { name: "Work has started" })).toBeFocused();
  const row = page.getByRole("listitem").filter({ hasText: "BIL-49" });
  await expect(row.getByText(/changing Invoice.java/)).toBeVisible();

  await page.getByRole("button", { name: "Pause project" }).press("Enter");
  await expect(page.getByRole("button", { name: "Resume project" })).toBeFocused();
  await expect(page.getByText(/BIL-49 finishes first/)).toBeVisible();
  await page.getByRole("button", { name: "Stop now" }).press("Enter");
  await expect(row.getByText("ready")).toBeVisible();
  // The next time nothing is asked.
  await page.getByRole("button", { name: "Resume", exact: true }).press("Enter");
  await expect(page.getByRole("heading", { name: "Work has started" })).toBeFocused();
  await expect(row.getByText(/changing Invoice.java/)).toBeVisible();
});

test("a small request runs at once until it is a commit", async ({ page }) => {
  await open(page, "/p/pr0004/plan");
  await page.getByRole("textbox", { name: /What do you want to build/ }).fill("Bill in many currencies");
  await size(page, "Enter");
  await page.getByRole("radio", { name: /Small/ }).click();
  await page.getByRole("button", { name: "Run it now" }).press("Enter");
  await page.getByRole("button", { name: "Trust and run" }).press("Enter");
  await expect(page.getByRole("heading", { name: "All tasks are done" })).toBeVisible({ timeout: 15_000 });
  await expect(page.getByText("Done, in your folder")).toBeVisible();
});

test("tasks change places with the mouse and with the keyboard, and keep the focus", async ({ page }) => {
  await open(page, "/p/pr0004/board");
  const list = page.getByRole("list", { name: "To do in Payment reminders" });
  const keys = () => list.locator("b").allTextContents();
  // A page opens a moment after the click, so each one is waited for.
  const leaveAndReturn = async () => {
    await page.getByRole("link", { name: "Code", exact: false }).first().click();
    await expect(page.getByRole("heading", { name: "Code" })).toBeVisible();
    await page.getByRole("link", { name: /^Board/ }).click();
    await expect(page.getByRole("heading", { name: "Board" })).toBeVisible();
  };
  await expect.poll(keys).toEqual(["BIL-41", "BIL-43"]);
  const places = async () => {
    await list.getByRole("listitem").last().scrollIntoViewIfNeeded();
    const first = await list.getByRole("listitem").first().boundingBox();
    const second = await list.getByRole("listitem").last().boundingBox();
    if (!first || !second) throw new Error("no tasks");
    return { first, second };
  };
  let { first, second } = await places();

  // Escape puts it back, and a drag that ends where it began changes nothing.
  await page.mouse.move(first.x + 40, first.y + 20);
  await page.mouse.down();
  await page.mouse.move(first.x + 40, second.y + second.height, { steps: 5 });
  await page.keyboard.press("Escape");
  await page.mouse.up();
  expect(await keys()).toEqual(["BIL-41", "BIL-43"]);
  // The list is at the end of the view, so that drag has scrolled it.
  ({ first, second } = await places());

  await page.mouse.move(first.x + 40, first.y + 20);
  await page.mouse.down();
  await page.mouse.move(first.x + 40, second.y + second.height, { steps: 5 });
  await page.mouse.up();
  await expect.poll(keys).toEqual(["BIL-43", "BIL-41"]);
  // The end of a drag is no click.
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await list.getByRole("link").last().focus();
  await page.keyboard.press("Alt+ArrowUp");
  await expect.poll(keys).toEqual(["BIL-41", "BIL-43"]);
  await expect(list.getByRole("link").first()).toBeFocused();
  // Read again from the backend: the order was saved.
  await leaveAndReturn();
  await expect.poll(keys).toEqual(["BIL-41", "BIL-43"]);
  await list.getByRole("link").first().focus();
  await page.keyboard.press("Alt+ArrowDown");
  await leaveAndReturn();
  await expect.poll(keys).toEqual(["BIL-43", "BIL-41"]);
});

test("a task opens in a drawer with its log, change and checks, and the user decides about it", async ({ page }) => {
  await open(page, "/p/pr0004/board");
  await page.getByRole("link", { name: /BIL-32/ }).click();
  const drawer = page.getByRole("dialog");
  await expect(drawer.getByText("attempt 2 of 2")).toBeVisible();
  // The log goes on by itself.
  await expect(drawer.getByRole("log")).toContainText("One test fails");
  await drawer.getByRole("button", { name: "More for BIL-32" }).click();
  for (const name of [/^Say something and try again/, /^Skip/, /^Mark as done/]) await expect(page.getByRole("menuitem", { name })).toHaveAttribute("aria-disabled", "true");
  await page.keyboard.press("Escape");
  await drawer.getByRole("tab", { name: "What it was told" }).click();
  await expect(drawer.getByText("What was wrong before")).toBeVisible();
  const text = drawer.getByLabel("The whole text");
  await expect(text).toContainText("expires after 24 hours FAILED");
  await text.evaluate((el) => (el.textContent = "x".repeat(3000)));
  expect(await text.evaluate((el) => el.scrollWidth - el.clientWidth), "a line without a space breaks").toBeLessThanOrEqual(0);
  const sideways = await drawer.getByRole("tabpanel").evaluate((el) => el.scrollWidth - el.clientWidth);
  expect(sideways, "long lines stay inside").toBeLessThanOrEqual(0);
  await drawer.getByRole("tab", { name: "Changes" }).click();
  await expect(drawer.getByRole("region", { name: "Diff of src/main/java/acme/IdempotencyStore.java" })).toBeVisible();
  await drawer.getByRole("tab", { name: "Checks" }).click();
  await expect(drawer.getByText("Tests: failed")).toBeVisible();
  await drawer.getByRole("tab", { name: "History" }).click();
  await drawer.getByRole("button", { name: /Show the log/ }).last().click();
  await expect(drawer.getByRole("tab", { name: "Log" })).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Escape");
  await expect(drawer).toHaveCount(0);
  await expect(page.getByRole("link", { name: /BIL-32/ })).toBeFocused();

  // The card, and not the band above the board that names it too.
  await page.locator("a.task", { hasText: "BIL-44" }).click();
  await expect(drawer).toBeVisible();
  await take(page, "More for BIL-44", /^Skip/);
  await page.getByRole("dialog", { name: "Skip BIL-44?" }).getByRole("button", { name: "Skip" }).click();
  await expect(page.getByRole("dialog", { name: "Skip BIL-44?" })).toHaveCount(0);
  await expect(drawer.getByText("skipped", { exact: true })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: /^Skipped/ })).toContainText("2");
});

/** The first list that can be sorted, and where its first and last rows are. */
async function sortable(page: Page) {
  const list = page.getByRole("list", { name: "To do in Payment reminders" });
  await list.getByRole("listitem").last().scrollIntoViewIfNeeded();
  const first = await list.getByRole("listitem").first().boundingBox();
  const last = await list.getByRole("listitem").last().boundingBox();
  if (!first || !last) throw new Error("no tasks");
  return { list, first, last };
}

test("a task moves only while the button is pressed, and Enter opens it after that", async ({ page }) => {
  await open(page, "/p/pr0004/board");
  const { list, first, last } = await sortable(page);
  const keys = () => list.locator("b").allTextContents();
  // Pressed, slid out sideways, and let go there.
  await page.mouse.move(first.x + 40, first.y + 20);
  await page.mouse.down();
  await page.mouse.move(first.x + first.width + 60, first.y + 20, { steps: 8 });
  await page.mouse.up();
  await page.mouse.move(last.x + 40, last.y + 30, { steps: 8 });
  const moved = await list.locator("li").evaluateAll((all) => all.map((li) => (li as HTMLElement).style.transform));
  expect(moved).toEqual(["", ""]);
  expect(await keys()).toEqual(["BIL-41", "BIL-43"]);

  await page.mouse.move(first.x + 40, first.y + 20);
  await page.mouse.down();
  await page.mouse.move(first.x + 40, last.y + last.height, { steps: 5 });
  await page.mouse.up();
  await expect.poll(keys).toEqual(["BIL-43", "BIL-41"]);
  await list.getByRole("link").first().focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog")).toBeVisible();
});

test("a drag scrolls the board at the end of the window", async ({ page }) => {
  await open(page, "/p/pr0004/board", { width: 1024, height: 420 });
  const first = page.getByRole("list", { name: "To do in Idempotent writes" }).getByRole("listitem").first();
  // What needs the user stands above the board.
  await first.scrollIntoViewIfNeeded();
  const row = await first.boundingBox();
  if (!row) throw new Error("no tasks");
  const scrolled = () => page.getByRole("region", { name: "Tasks" }).locator("> .scroll > .scroll").evaluate((box) => box.scrollTop);
  const before = await scrolled();
  await page.mouse.move(row.x + 40, row.y + 20);
  await page.mouse.down();
  await page.mouse.move(row.x + 40, 415, { steps: 5 });
  await expect.poll(async () => (await scrolled()) - before).toBeGreaterThan(50);
  await page.keyboard.press("Escape");
  await page.mouse.up();
});

test("a held key loses no move", async ({ page }) => {
  await page.goto("/?mock=many#/p/pr0004/board");
  await page.locator('a[href$="task=task-35"]').focus();
  const list = page.locator('ul[aria-label^="To do"]').first();
  const place = async () => (await list.locator("b").allTextContents()).indexOf("BIL-35");
  const from = await place();
  for (let i = 0; i < 15; i += 1) {
    await page.keyboard.press("Alt+ArrowDown");
    await page.waitForTimeout(35);
  }
  await expect.poll(place).toBe(Math.min(from + 15, (await list.locator("b").count()) - 1));
});

test("the focus is never lost after Hide, or after a drawer that another screen opened", async ({ page }) => {
  await open(page, "/p/pr0004/board");
  await page.getByRole("button", { name: /^Blocked/ }).press("Enter");
  await page.getByRole("button", { name: "Hide" }).press("Enter");
  await expect(page.getByRole("button", { name: /^Blocked/ })).toBeFocused();

  await page.evaluate(() => (window.location.hash = "/w/ws0001/overview"));
  await page.getByRole("link", { name: "Open BIL-44" }).click();
  await page.getByRole("dialog").waitFor();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.locator("#main")).toBeFocused();
  await page.goBack();
  await expect(page.getByRole("heading", { name: "Acme Platform" })).toBeVisible();
});

test("limits stay in their column in the smallest window", async ({ page }) => {
  await open(page, "/w/ws0001/budget", { width: 960, height: 600 });
  const rows = page.getByRole("region", { name: /^Limits/ }).getByRole("listitem");
  await expect(rows.first()).toBeVisible();
  for (const row of await rows.all()) expect(await row.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
});

for (const route of ["/w/ws0001/budget", "/p/pr0004/budget"])
  test(`${route} does not scroll sideways at 200% zoom`, async ({ page }) => {
    await open(page, route, { width: 640, height: 410 });
    await expect(page.getByRole("region", { name: /^Limits/ })).toBeVisible();
    expect(await page.locator("#main").evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
  });

test("a second threshold can be typed while the first is saved", async ({ page }) => {
  await open(page, "/w/ws0001/budget");
  await page.getByLabel("Warn at").fill("60");
  await page.keyboard.press("Tab");
  await page.keyboard.type("80", { delay: 120 });
  await page.waitForTimeout(500);
  await expect(page.getByLabel("Pause at")).toHaveValue("80");
});

test("the switch keeps the focus", async ({ page }) => {
  await open(page, "/w/ws0001/budget");
  const sw = page.getByRole("button", { name: /Step down/ });
  await sw.focus();
  await page.keyboard.press("Space");
  await expect(sw).toHaveAttribute("aria-pressed", "false");
  await expect(sw).toBeFocused({ timeout: 1000 });
});

test("one click turns the switch right after a threshold was typed", async ({ page }) => {
  await open(page, "/w/ws0001/budget");
  await page.getByLabel("Warn at").fill("60");
  await page.getByRole("button", { name: /Step down/ }).click({ delay: 60 });
  await expect(page.getByRole("button", { name: /Step down/ })).toHaveAttribute("aria-pressed", "false", { timeout: 2000 });
});

test("the gauge in the top bar says what it is", async ({ page }) => {
  await open(page, "/w/ws0001/budget");
  const link = page.getByRole("link").filter({ has: page.getByRole("meter", { name: "Daily budget used" }) });
  await expect(link).toHaveAccessibleName(/budget/i);
});

for (const [width, height] of [[1024, 700], [640, 410]] as const)
  test(`a question can be answered with the mouse in a window of ${width} x ${height}`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await page.goto("/?mock=ask#/w/ws0001/live");
    const deny = page.getByRole("button", { name: "Deny" });
    await expect(deny).toBeAttached();
    const pane = await page.getByRole("article").filter({ has: deny }).boundingBox();
    if (!pane) throw new Error("no pane");
    await page.mouse.move(pane.x + 40, pane.y + 20);
    const isOnTop = () =>
      deny.evaluate((el) => {
        const { x, y, width: w, height: h } = el.getBoundingClientRect();
        return el.contains(document.elementFromPoint(x + w / 2, y + h / 2));
      });
    await expect(async () => {
      await page.mouse.wheel(0, 200);
      expect(await isOnTop()).toBe(true);
    }).toPass({ timeout: 5000 });
  });

test("a double click answers one question, and the thin sidebar shows that one waits", async ({ page }) => {
  await page.goto("/?mock=ask#/w/ws0001/live");
  const allow = page.getByRole("button", { name: "Allow once" });
  await expect(allow).toHaveAttribute("aria-disabled", "false");
  await allow.click({ clickCount: 2, delay: 60 });
  await expect(page.getByText("docker compose down")).toBeVisible();
  await page.waitForTimeout(700);
  await expect(allow).toHaveAttribute("aria-disabled", "false");
  await page.getByRole("button", { name: /collapse sidebar/ }).click();
  const link = page.getByRole("link", { name: /^New/ });
  const [rail, mark] = [await link.boundingBox(), await link.locator(".asks").boundingBox()];
  if (!rail || !mark) throw new Error("no mark");
  expect(mark.x + mark.width).toBeLessThanOrEqual(rail.x + rail.width + 1);
});

test("a message waits until the session has read it, and is in the log after that", async ({ page }) => {
  await open(page, "/w/ws0001/live", { width: 1024, height: 700 });
  const pane = page.getByRole("article", { name: "BIL-32 live" });
  const box = pane.getByRole("textbox", { name: "Message to BIL-32" });
  await box.fill("Keep the old header too.");
  await box.press("Enter");
  const waiting = pane.getByRole("list", { name: "Messages that wait" });
  await expect(waiting).toContainText("Keep the old header too.");
  await expect(box).toBeFocused();
  await expect(waiting).toHaveCount(0, { timeout: 10_000 });
  await expect(pane.locator(".ln.you")).toContainText("Keep the old header too.");

  // One that waits takes room from the log, whose newest line stays in view. The log is at rest before.
  await page.waitForTimeout(1500);
  await box.fill("And say so in the README.");
  await box.press("Enter");
  await expect(waiting).toBeVisible();
  const hidden = () => pane.getByRole("log").evaluate((el) => el.scrollHeight - el.scrollTop - el.clientHeight);
  await expect.poll(hidden, { timeout: 1500 }).toBeLessThan(2);
});

test("a task pauses after its step, waits on the board and on Live, and goes on", async ({ page }) => {
  await open(page, "/w/ws0001/live");
  const pane = page.getByRole("article", { name: "BIL-32 live" });
  await pane.getByRole("button", { name: "Pause BIL-32" }).press("Enter");
  await expect(pane.getByRole("button", { name: "Pausing BIL-32" })).toBeFocused();
  const resume = pane.getByRole("button", { name: "Resume BIL-32" });
  await expect(resume).toBeVisible({ timeout: 10_000 });
  await expect(resume).toBeFocused();
  await expect(pane.getByText("paused", { exact: true })).toBeVisible();
  await pane.getByRole("link", { name: "BIL-32" }).click();
  await expect(page.getByRole("dialog").getByRole("button", { name: "Resume BIL-32" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  const column = page.getByRole("region", { name: "In progress" });
  await expect(column.getByRole("link", { name: /BIL-32/ })).toContainText("paused");
  await page.getByRole("link", { name: /^Live/ }).click();
  await pane.getByRole("button", { name: "Resume BIL-32" }).click();
  await expect(pane.getByRole("button", { name: "Pause BIL-32" })).toBeVisible();
});

test("everything pauses, and only that goes on", async ({ page }) => {
  await open(page, "/w/ws0001/live");
  const pause = page.getByRole("button", { name: "Pause all" });
  // It does nothing before it is known what runs.
  await expect(pause).toHaveAttribute("aria-disabled", "false");
  await pause.press("Enter");
  const all = page.getByRole("button", { name: "Resume all" });
  await expect(all).toBeFocused();
  // One is checked, which ends by itself.
  await expect(page.getByRole("button", { name: /^Resume [A-Z]/ })).toHaveCount(2, { timeout: 10_000 });
  await all.press("Enter");
  await expect(page.getByRole("button", { name: "Pause all" })).toBeFocused();
  await expect(page.getByRole("button", { name: /^Resume/ })).toHaveCount(0);
});

test("a cancelled task stays on Live with the reason, and needs the user", async ({ page }) => {
  await open(page, "/w/ws0001/live");
  await page.getByRole("button", { name: "Cancel BIL-32" }).click();
  const dialog = page.getByRole("dialog", { name: "Cancel BIL-32?" });
  await dialog.getByRole("textbox", { name: "Why?" }).fill("It changes the wrong filter.");
  await dialog.getByRole("button", { name: "Cancel the task" }).click();
  await expect(dialog).toHaveCount(0);
  const cancelling = page.getByRole("button", { name: "Cancelling BIL-32" });
  await expect(cancelling).toBeFocused();
  await expect(page.getByRole("textbox", { name: "Message to BIL-32" })).toHaveAttribute("readonly");
  // Its pane says how it ended, and nobody can pause or cancel it any more.
  const pane = page.getByRole("article", { name: "BIL-32 live" });
  await expect(pane).toContainText("You cancelled it: It changes the wrong filter.");
  await expect(cancelling).toHaveCount(0);
  await expect(pane).toBeFocused();
  await page.getByRole("link", { name: "Overview", exact: true }).click();
  await expect(page.getByText(/You cancelled it: It changes the wrong filter\./)).toBeVisible();
});

test("a message that is half written outlives the moment in which its task is ready", async ({ page }) => {
  await open(page, "/w/ws0001/live");
  const pane = page.getByRole("article", { name: "BIL-32 live" });
  await pane.getByRole("button", { name: "Pause BIL-32" }).click();
  const resume = pane.getByRole("button", { name: "Resume BIL-32" });
  await expect(resume).toBeVisible({ timeout: 10_000 });
  await pane.getByRole("textbox", { name: "Message to BIL-32" }).fill("Also the");
  await resume.click();
  await expect(pane).toHaveCount(0);
  await expect(pane.getByRole("textbox", { name: "Message to BIL-32" })).toHaveValue("Also the", { timeout: 10_000 });
});

/** How far anything in a pane sticks out of it sideways. */
const wider = (page: Page) =>
  page.getByRole("article").first().evaluate((pane) => {
    const right = pane.getBoundingClientRect().right;
    const parts = [...pane.querySelectorAll("button, li, p, input, textarea")].filter((el) => el.getClientRects().length > 0);
    return Math.max(...parts.map((el) => el.getBoundingClientRect().right - right));
  });

for (const width of [1024, 1280])
  test(`200 checkpoints with long names fit in a pane at ${width} px, the newest in view`, async ({ page }) => {
    await page.setViewportSize({ width, height: 820 });
    await page.goto("/?mock=many#/w/ws0001/live");
    const pane = page.getByRole("article", { name: "BIL-32 live" });
    const button = pane.getByRole("button", { name: "Checkpoints of BIL-32" });
    await button.press("Enter");
    const list = pane.getByRole("radiogroup", { name: "Checkpoints of BIL-32" });
    await expect(list.getByRole("radio")).not.toHaveCount(0);
    expect(await list.getByRole("radio").count()).toBeGreaterThan(200);
    await expect(list.getByRole("radio").last()).toBeInViewport({ ratio: 1 });
    await expect(list.getByRole("radio").last()).toBeChecked();
    await expect(list.getByRole("radio").first()).not.toBeInViewport();
    expect(await wider(page)).toBeLessThanOrEqual(0);
    expect(await list.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
    await page.keyboard.press("Enter");
    await expect(pane.getByRole("log")).toBeVisible();
    await expect(button).toBeFocused();
  });

test("the narrowest pane has room for its buttons and the end of its tape", async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 700 });
  await page.goto("/?mock=many#/w/ws0001/live");
  const pane = page.getByRole("article", { name: "BIL-32 live" });
  await expect(pane.getByRole("img", { name: /checkpoints$/ })).toBeVisible();
  expect(Math.round((await pane.boundingBox())!.width)).toBe(280);
  expect(await wider(page)).toBeLessThanOrEqual(0);
  const now = pane.locator(".tape > .now");
  // The longest words that its buttons can have.
  await pane.getByRole("button", { name: "Cancel BIL-32" }).click();
  await page.getByRole("button", { name: "Cancel the task" }).click();
  await expect(pane.getByRole("button", { name: "Cancelling BIL-32" })).toBeVisible();
  expect(await wider(page)).toBeLessThanOrEqual(0);
  const inside = (await pane.boundingBox())!;
  const tick = (await now.boundingBox())!;
  // The sample's tape is short, so it begins at the left.
  expect(tick.x).toBeLessThan(inside.x + 200);
  await pane.locator(".tape").evaluate((tape) => {
    for (let i = 0; i < 90; i += 1) tape.prepend(document.createElement("i"));
  });
  const end = (await now.boundingBox())!;
  expect(end.x + end.width).toBeLessThanOrEqual(inside.x + inside.width);
});

test("the keyboard alone goes back to a checkpoint on Live, and the task goes on", async ({ page }) => {
  await open(page, "/w/ws0001/live");
  const pane = page.getByRole("article", { name: "BIL-32 live" });
  const toggle = pane.getByRole("button", { name: "Checkpoints of BIL-32" });
  await toggle.press("Enter");
  const newest = pane.getByRole("radio").last();
  await expect(newest).toBeChecked();
  await newest.press("ArrowUp");
  await expect(newest).not.toBeChecked();
  await expect(pane.getByRole("radio", { checked: true })).toBeFocused();
  await page.keyboard.press("Tab");
  const back = pane.getByRole("button", { name: "Go back to here" });
  await expect(back).toBeFocused();
  await expect(back).toBeInViewport({ ratio: 1 });
  await page.keyboard.press("Enter");
  await expect(toggle).toBeFocused();
  await expect(pane.getByText("Its files are back at a checkpoint.")).toBeVisible();
  await toggle.press("Enter");
  await expect(pane.getByRole("radio", { name: /^Before you went back/ })).toBeChecked();
  await toggle.press("Enter");
  await pane.getByRole("button", { name: "Resume BIL-32" }).press("Enter");
  await expect(pane.getByRole("button", { name: "Pause BIL-32" })).toBeVisible();
});

test("a fork takes the pane away for a moment, and not the keyboard", async ({ page }) => {
  await open(page, "/w/ws0001/live", { width: 1024, height: 700 });
  const pane = page.getByRole("article", { name: "BIL-32 live" });
  await pane.getByRole("button", { name: "Checkpoints of BIL-32" }).press("Enter");
  await pane.getByText("More", { exact: true }).press("Enter");
  const fork = pane.getByRole("button", { name: "Fork a new attempt from here" });
  await fork.press("Enter");
  await expect(page.getByText("A new attempt of BIL-32 starts")).toBeVisible();
  await expect(pane).toHaveCount(0);
  expect(await page.evaluate(() => document.activeElement?.id)).toBe("main");
  await expect(pane).toBeVisible({ timeout: 10_000 });
});

for (const [width, height] of [[1024, 700], [1280, 820], [640, 410]] as const)
  test(`every way back can be reached in a window of ${width} x ${height}`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await page.goto("/?mock=many#/w/ws0001/live");
    const pane = page.getByRole("article", { name: "BIL-32 live" });
    await pane.getByRole("button", { name: "Checkpoints of BIL-32" }).click();
    await pane.getByText("More", { exact: true }).click();
    for (const name of ["Go back to here", "Fork a new attempt from here", "Retry with this prompt"]) {
      const button = pane.getByRole("button", { name });
      await button.scrollIntoViewIfNeeded();
      await expect(button).toBeInViewport({ ratio: 1 });
      await button.click({ trial: true });
    }
    expect(await wider(page)).toBeLessThanOrEqual(0);
  });

test("the drawer goes back to a checkpoint, and keeps the focus", async ({ page }) => {
  await open(page, "/p/pr0004/board?task=task-32", { width: 1024, height: 700 });
  await page.getByRole("tab", { name: "History" }).click();
  const first = page.getByRole("button", { name: /^Go back to here: Start of attempt 2/ });
  await first.press("Enter");
  const dialog = page.getByRole("dialog", { name: "Go back in BIL-32" });
  await expect(dialog).toBeFocused();
  // In the first moment the dialog does not hear the key. Nobody is that fast, but this test is.
  await expect(async () => {
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0, { timeout: 1000 });
  }).toPass();
  await expect(first).toBeFocused();
  await first.press("Enter");
  await dialog.getByText("More", { exact: true }).press("Enter");
  const box = dialog.getByRole("textbox");
  await box.fill("Only the filter.");
  await dialog.getByRole("button", { name: "Retry with this prompt" }).press("Enter");
  await expect(dialog).toHaveCount(0);
  const drawer = page.getByRole("dialog");
  await expect(drawer.getByText("Only the filter.")).toBeVisible();
  // Its row loses the button when the task is ready, and the drawer takes the keyboard right after.
  await expect(drawer.getByRole("button", { name: /^Go back to here/ })).toHaveCount(0);
  await expect.poll(() => drawer.evaluate((el) => el.contains(document.activeElement))).toBe(true);
});

for (const [width, height] of [[1024, 700], [1280, 820]] as const)
  test(`what needs the user leaves the panes their room at ${width} px, and goes when it is done`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await page.goto("/?mock=circles#/w/ws0001/live");
    const band = page.getByRole("region", { name: "Needs you", exact: true });
    const rows = band.getByRole("region", { name: /needs you$/ });
    await expect(rows).toHaveCount(2);
    expect(await band.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
    const pane = await page.getByRole("article").first().boundingBox();
    expect(pane!.height).toBeGreaterThanOrEqual(360);
    await band.getByRole("button", { name: "Show all 4" }).press("Enter");
    await expect(rows).toHaveCount(4);
    await expect(band.getByRole("region", { name: "SHA-8 needs you" }).getByRole("button", { name: /^Roll back/ })).toHaveCount(0);
    const back = band.getByRole("region", { name: "WEB-19 needs you" }).getByRole("button", { name: "Roll back 2 steps" });
    await expect(back).not.toHaveAttribute("aria-disabled", "true");
    await back.press("Enter");
    // The keyboard stays with what is left.
    await expect(rows).toHaveCount(3);
    await expect(band).toBeFocused();
    await expect(page.getByRole("button", { name: "Resume WEB-19" })).toBeVisible();
    // Each has one band, here and on the page of its project.
    await expect(band.getByRole("region", { name: "SHA-8 needs you" })).toHaveCount(1);
    await page.getByRole("navigation", { name: "Main" }).getByRole("combobox", { name: "Project" }).click();
    await page.getByRole("option", { name: "shared-lib" }).click();
    await expect(rows).toHaveCount(1);
    await expect(rows).toHaveAccessibleName("SHA-8 needs you");
    await page.getByRole("tab", { name: "Plan" }).click();
    await expect(rows).toHaveCount(1);
    await expect(rows.getByRole("button", { name: "More for SHA-8" })).not.toHaveAttribute("aria-disabled", "true");
    await take(page, "More for SHA-8", /^Skip/, "Enter");
    await page.getByRole("dialog").getByRole("button", { name: "Skip" }).press("Enter");
    await expect(band).toHaveCount(0);
    await expect(page.getByRole("link", { name: /^New/ })).toHaveAccessibleName(/2 things need you/);
  });

test("a branch is made, and merged only when its work is over", async ({ page }) => {
  await page.goto("/#/p/pr0004/branches");
  await page.getByRole("button", { name: "New branch", exact: true }).click();
  await page.getByLabel("Name", { exact: true }).fill("feat/later");
  await page.getByRole("button", { name: "Create branch" }).press("Enter");
  await page.getByRole("listitem", { name: "feat/later" }).getByRole("button").press("Enter");
  await expect(page.getByRole("region", { name: "About feat/later" })).toContainText("Empty");
  const name = "lodestone/safer-invoices-4f9d";
  const row = page.getByRole("region", { name: `About ${name}` });
  const merge = async () => {
    await page.getByRole("listitem", { name }).getByRole("button").press("Enter");
    await row.getByRole("button", { name: /^Merge .* into main$/ }).press("Enter");
    await row.getByRole("button", { name: /Merge it now$/ }).press("Enter");
  };
  await merge();
  await expect(row.getByRole("alert")).toContainText("is still being worked on");

  await page.goto("/?mock=quick#/p/pr0004");
  await page.getByRole("button", { name: "Resume project" }).click();
  await page.getByRole("link", { name: "Branches", exact: true }).click();
  await page.getByRole("listitem", { name }).getByRole("button").press("Enter");
  await expect(row).toContainText("Ready", { timeout: 15_000 });
  await merge();
  await expect(row).toContainText("Merged");
  await expect(row.getByRole("button", { name: /into main$/ })).toHaveCount(0);
});

test("lines of two subagents come in below their own line, and the reader keeps the place", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 700 });
  await page.goto("/?mock=circles#/w/ws0001/live");
  const log = page.getByRole("article", { name: "BIL-32 live" }).getByRole("log");
  await expect(log.locator(".ln.sub").first()).toBeVisible();
  const mainLine = log.locator(".ln", { hasText: "doc-writer: describe" });
  // A low box, so that the log is longer than it. It follows the end first.
  await log.evaluate((el) => (el.style.maxHeight = "60px"));
  await page.waitForTimeout(200);
  // The reader goes up a little and stays there, with the second subagent's line at the top.
  await log.evaluate((el) => {
    const line = [...el.querySelectorAll(".ln")].find((l) => l.textContent?.includes("doc-writer: describe"));
    if (!line) throw new Error("the line is not on the screen");
    el.scrollTop += line.getBoundingClientRect().top - el.getBoundingClientRect().top - 4;
  });
  await page.waitForTimeout(200);
  const placeOf = () => mainLine.evaluate((el) => el.getBoundingClientRect().top - el.closest(".log")!.getBoundingClientRect().top);
  const before = await placeOf();
  const total = await log.evaluate((el) => el.scrollHeight);
  // More of the first subagent's lines are put above that line meanwhile.
  await expect.poll(() => log.evaluate((el) => el.scrollHeight), { timeout: 15_000 }).toBeGreaterThan(total + 40);
  await page.waitForTimeout(3000);
  expect(Math.abs((await placeOf()) - before)).toBeLessThan(3);
  await log.evaluate((el) => el.scrollTo(0, 0));
  await log.evaluate((el) => (el.style.maxHeight = ""));
  await log.evaluate((el) => el.scrollTo(0, el.scrollHeight));
  await expect(log.locator(".ln").last()).toContainText("Replay and conflict have a test each.", { timeout: 15_000 });
  const lines = await log.locator(".ln").evaluateAll((all) =>
    all.sort((a, b) => a.getBoundingClientRect().top - b.getBoundingClientRect().top).map((l) => l.lastElementChild?.textContent ?? ""),
  );
  const from = lines.findIndex((l) => l.startsWith("doc-writer"));
  expect(lines.slice(from)).toEqual([
    "doc-writer: describe the 409 answer", "docs/api/invoices.md", "The 409 answer is not described yet.", "docs/api/invoices.md",
    "The 409 answer has its own part now.", "Replay and conflict have a test each.",
  ]);
});

test("in a tiny window the band and the panes can both be reached", async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 410 });
  await page.goto("/?mock=circles#/w/ws0001/live");
  const band = page.getByRole("region", { name: "Needs you", exact: true });
  await expect(band).toBeVisible();
  expect(await band.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
  await band.getByRole("button", { name: /^Show all/ }).press("Enter");
  await band.getByRole("button", { name: "Roll back 2 steps" }).scrollIntoViewIfNeeded();
  await expect(band.getByRole("button", { name: "Roll back 2 steps" })).toBeInViewport({ ratio: 1 });
  const box = page.getByRole("textbox", { name: "Message to BIL-32" });
  await box.scrollIntoViewIfNeeded();
  await expect(box).toBeInViewport({ ratio: 1 });
  await box.click({ trial: true });
});

test("the keyboard alone changes a rule, applies it and takes it back", async ({ page }) => {
  await open(page, "/w/ws0001/library");
  const name = page.getByLabel("Name", { exact: true });
  await name.fill("Java code");
  await name.press("Enter");
  await expect(page.getByRole("heading", { name: "Java code" })).toBeVisible();
  await expect(name).toBeFocused();

  // A new one: the form changes, and the keyboard is still on it.
  await page.getByRole("button", { name: "New rule" }).press("Enter");
  await expect(page.getByRole("form", { name: "New rule" })).toBeVisible();
  await page.getByLabel("Name", { exact: true }).fill("Logging");
  await page.getByLabel("Content").fill("Never log a customer's name.");
  await page.getByRole("button", { name: "Save", exact: true }).press("Enter");
  await expect(page.getByRole("form", { name: "Logging" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Save" })).toBeFocused();

  await page.getByRole("tab", { name: "Everything" }).focus();
  // The tabs move the focus a moment after the key. Nobody types faster than that, but this test does.
  for (const tab of ["What Claude reads", "Who wins", "Who gets what", "Files in projects"]) {
    await page.keyboard.press("ArrowRight");
    await expect(page.getByRole("tab", { name: tab })).toBeFocused();
  }
  // No project is chosen before the user does it.
  await expect(page.getByRole("button", { name: "Choose a project first" })).toBeVisible();
  await page.getByRole("button", { name: "All", exact: true }).press("Enter");
  const apply = page.getByRole("button", { name: "Apply to 6 projects" });
  await apply.press("Enter");
  await expect(page.getByText("Library applied")).toBeVisible();
  await expect(page.getByRole("button", { name: "Nothing to apply" })).toBeFocused();
  await page.getByRole("button", { name: "Undo", exact: true }).press("Enter");
  await expect(page.locator("#main")).toBeFocused();
  // Every project is as before, and again none is chosen.
  await expect(page.getByRole("button", { name: "Choose a project first" })).toBeVisible();
  await page.getByRole("button", { name: "All", exact: true }).press("Enter");
  await expect(apply).toBeVisible();
});

test("sources change places with the mouse and with the keyboard", async ({ page }) => {
  await open(page, "/w/ws0001/library/precedence");
  const rows = page.getByRole("list", { name: /^Sources/ }).getByRole("listitem");
  await expect(rows).toHaveCount(6);
  const up = page.getByRole("button", { name: "Move Module conventions up" });
  await up.focus();
  await page.keyboard.press("Alt+ArrowUp");
  await page.keyboard.press("Alt+ArrowUp");
  await expect(rows.nth(1)).toContainText("Module conventions");
  await expect(up).toBeFocused();
  await expect(page.getByText(/Module conventions win/)).toBeVisible();
  const [from, to] = [await rows.nth(1).boundingBox(), await rows.nth(3).boundingBox()];
  if (!from || !to) throw new Error("no rows");
  await page.mouse.move(from.x + 60, from.y + 20);
  await page.mouse.down();
  await page.mouse.move(to.x + 60, to.y + to.height, { steps: 8 });
  await page.mouse.up();
  await expect(rows.nth(3)).toContainText("Module conventions");
  await expect(page.getByText(/Workspace rules win/)).toBeVisible();
});

test("a pack is looked at and taken with the keyboard alone", async ({ page }) => {
  await open(page, "/w/ws0001/library/packs");
  await page.getByLabel("Folder or git URL").focus();
  await page.keyboard.type("/home/you/old-setup");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "old-setup" })).toBeFocused();
  // Back, and then the button that takes them.
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Add 4 items" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.locator("#main")).toBeFocused();
  await expect(page.getByText("old-setup", { exact: true })).toBeVisible();
});

test("a setup becomes a first workspace, and fits into the smallest window", async ({ page }) => {
  await open(page, "/setup", { width: 960, height: 600 });
  await page.getByRole("button", { name: "Continue" }).click();
  await page.getByRole("button", { name: "Choose folder" }).click();
  await choose(page, page.getByLabel("Into the library of"), "A new workspace");
  await page.getByLabel("Name of the new workspace").fill("Billing");
  for (const size of [{ width: 960, height: 600 }, { width: 640, height: 410 }]) {
    await page.setViewportSize(size);
    expect(await overflow(page, "#main"), `at ${size.width}`).toBeLessThanOrEqual(0);
  }
  await page.getByRole("button", { name: "Add 5 items" }).click();
  await expect(page.getByRole("heading", { name: "Library" })).toBeVisible();
  await page.setViewportSize({ width: 960, height: 600 });
  await expect(page.getByRole("form", { name: "Error messages" })).toBeVisible();
});

test("a review of a pack fits into the smallest window", async ({ page }) => {
  await open(page, "/w/ws0001/library/packs");
  await page.getByLabel("Folder or git URL").fill("/home/you/old-setup");
  await page.getByRole("button", { name: "Preview pack" }).click();
  await page.getByRole("button", { name: /^Format/ }).click();
  await expect(page.getByRole("region", { name: "Text of Format" })).toBeVisible();
  for (const size of [{ width: 960, height: 600 }, { width: 640, height: 410 }]) {
    await page.setViewportSize(size);
    expect(await overflow(page, "#main"), `at ${size.width}`).toBeLessThanOrEqual(0);
  }
});

test("the library fits into the smallest window and a very narrow one", async ({ page }) => {
  for (const size of [{ width: 960, height: 600 }, { width: 640, height: 410 }]) {
    for (const route of ["library", "library?kind=hook", "library?kind=agent", "library/projects", "library/precedence", "library/apply", "library/drift", "library/effective?path=src/db/A.java", "library/packs"]) {
      await open(page, `/w/ws0001/${route}`, size);
      await expect(page.getByRole("tabpanel").getByRole("button").or(page.getByRole("tabpanel").getByRole("textbox")).or(page.getByRole("tabpanel").getByRole("checkbox")).first()).toBeVisible();
      expect(await overflow(page, "#main"), `${route} at ${size.width}`).toBeLessThanOrEqual(0);
    }
  }
});

test("the user's change goes from the folder to a pull request, one click after the other", async ({ page }) => {
  await page.goto("/#/p/pr0004/code");
  const git = page.getByRole("region", { name: "Git" });
  await expect(git).toContainText("feat/login");
  await page.getByLabel("Message").fill("fix(user): trim a name");
  await page.getByRole("button", { name: "Commit 2 files" }).click();
  // Its own hooks may run, so an untrusted project is asked about once.
  await page.getByRole("dialog").getByRole("button", { name: "Trust and run" }).click();
  await expect(git).toContainText("1 commit not pushed");
  await expect(page.getByRole("button", { name: "Undo the commit" })).toBeVisible();
  await git.getByRole("button", { name: "Push" }).click();
  await choose(page, git.getByRole("combobox"), "main");
  await git.getByRole("button", { name: "Create pull request into main" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Push and create" }).click();
  await expect(page.getByRole("dialog")).toContainText("pull/7");
  await page.getByRole("dialog").getByRole("button", { name: "Close" }).last().click();
  await expect(git).toContainText("pull request open");
});
