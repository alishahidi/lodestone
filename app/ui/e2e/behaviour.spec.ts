import { expect, test, type Page } from "@playwright/test";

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
  await expect(page.getByRole("button", { name: "Collapse", exact: true })).toBeInViewport({ ratio: 1 });
  expect(await page.evaluate(() => document.documentElement.scrollHeight - innerHeight)).toBeLessThanOrEqual(0);
});

test("a dialog scrolls when the window is shorter than it", async ({ page }) => {
  await open(page, "/w/ws0001", { width: 640, height: 410 }); // 1280x820 at 200% zoom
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
  await page.goto("/#/p/pr0004");
  await page.getByRole("button", { name: "Delete project" }).click();
  await page.keyboard.type("billing-api");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "Acme Platform" })).toBeVisible();
  await expect(main).toBeFocused();
});

test("a new task prefix shows in the activity", async ({ page }) => {
  await open(page, "/p/pr0004");
  await expect(page.getByText("BIL-32")).toBeVisible();
  const opener = page.getByRole("button", { name: "Edit project" });
  await opener.click();
  await page.getByLabel("Task prefix").fill("web");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toContainText("web-app already uses");
  await page.getByLabel("Task prefix").fill("pay");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(page.getByText("PAY-32")).toBeVisible();
  await expect(opener).toBeFocused();

  // The longest key pushes the text aside instead of covering it.
  await opener.click();
  await page.getByLabel("Task prefix").fill("WWWWWWWW");
  await page.keyboard.press("Enter");
  const key = await page.getByText("WWWWWWWW-32").boundingBox();
  const text = await page.getByText("now in progress").boundingBox();
  expect((key?.x ?? 0) + (key?.width ?? 0)).toBeLessThan(text?.x ?? 0);
});

test("the keyboard alone sizes a request, and focus is never lost", async ({ page }) => {
  await open(page, "/p/pr0004");
  const box = page.getByRole("textbox", { name: /What do you want to build/ });
  await box.fill("Bill in many currencies");
  await page.keyboard.press("Tab"); // Attach is disabled, so this is Continue
  await page.keyboard.press("Enter");
  await expect(page.getByRole("tab", { name: "Plan" })).toHaveAttribute("aria-selected", "true");
  await expect(box).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Cancel" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Size this request" })).toBeEnabled();
  await expect(box).toBeFocused();

  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("radio", { name: /Large/ })).toBeChecked();
  await expect(box).toBeFocused();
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
  await page.keyboard.press("Tab");
  await page.keyboard.press("Space");
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("radio", { name: "Any ISO 4217 code" })).toBeChecked();
  await expect(page.getByRole("status")).toHaveText("1 of 5 answered");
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
  await page.getByRole("button", { name: "Size this request" }).click();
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
  await page.getByRole("button", { name: "Size this request" }).click();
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
  await page.getByRole("button", { name: "Size this request" }).click();
  await expect(page.getByRole("radio", { name: /Large/ })).toBeVisible();
  const wider = await page.locator("#main").evaluate((main) => main.scrollWidth - main.clientWidth);
  expect(wider).toBe(0);
});

test("the keyboard alone trusts a project, starts it, pauses it and stops it", async ({ page }) => {
  await page.goto("/?mock=working#/p/pr0004/plan");
  await page.getByRole("textbox", { name: /What do you want to build/ }).fill("Bill in many currencies");
  await page.getByRole("button", { name: "Size this request" }).press("Enter");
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
  await page.getByRole("button", { name: "Size this request" }).press("Enter");
  await page.getByRole("radio", { name: /Small/ }).click();
  await page.getByRole("button", { name: "Run it now" }).press("Enter");
  await page.getByRole("button", { name: "Trust and run" }).press("Enter");
  await expect(page.getByRole("heading", { name: "All tasks are done" })).toBeVisible({ timeout: 15_000 });
  await expect(page.getByText("Commit 4f1c2ab")).toBeVisible();
});

test("tasks change places with the mouse and with the keyboard, and keep the focus", async ({ page }) => {
  await open(page, "/p/pr0004/board");
  const list = page.getByRole("list", { name: "To do in Payment reminders" });
  const keys = () => list.locator("b").allTextContents();
  await expect.poll(keys).toEqual(["BIL-41", "BIL-43"]);
  const first = await list.getByRole("listitem").first().boundingBox();
  const second = await list.getByRole("listitem").last().boundingBox();
  if (!first || !second) throw new Error("no tasks");

  // Escape puts it back, and a drag that ends where it began changes nothing.
  await page.mouse.move(first.x + 40, first.y + 20);
  await page.mouse.down();
  await page.mouse.move(first.x + 40, second.y + second.height, { steps: 5 });
  await page.keyboard.press("Escape");
  await page.mouse.up();
  expect(await keys()).toEqual(["BIL-41", "BIL-43"]);

  await page.mouse.move(first.x + 40, first.y + 20);
  await page.mouse.down();
  await page.mouse.move(first.x + 40, second.y + second.height, { steps: 5 });
  await page.mouse.up();
  await expect.poll(keys).toEqual(["BIL-43", "BIL-41"]);

  await list.getByRole("listitem").last().focus();
  await page.keyboard.press("Alt+ArrowUp");
  await expect.poll(keys).toEqual(["BIL-41", "BIL-43"]);
  await expect(list.getByRole("listitem").first()).toBeFocused();
  // Read again from the backend: the order was saved.
  await page.getByRole("tab", { name: "Overview" }).click();
  await page.getByRole("tab", { name: "Board" }).click();
  await expect.poll(keys).toEqual(["BIL-41", "BIL-43"]);
  await list.getByRole("listitem").first().focus();
  await page.keyboard.press("Alt+ArrowDown");
  await page.getByRole("tab", { name: "Overview" }).click();
  await page.getByRole("tab", { name: "Board" }).click();
  await expect.poll(keys).toEqual(["BIL-43", "BIL-41"]);
});
