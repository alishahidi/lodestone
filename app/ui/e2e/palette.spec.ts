import { expect, test } from "@playwright/test";
import { contrast, cut, focused, open, showTheme, spoil } from "./page";

test("the keyboard alone finds a task, a page and an action from any screen", async ({ page }) => {
  await open(page, "/p/pr0004/plan");
  const box = page.getByRole("combobox", { name: "Search or run" });
  const picked = page.getByRole("option", { selected: true });
  await expect(page.getByRole("heading", { name: "billing-api" })).toBeVisible();
  await page.keyboard.press("Control+k");
  await expect(box).toBeFocused();
  await expect(picked).toContainText("Plan something in billing-api");
  // The library is there too, so nothing more comes in at the end.
  await expect(page.getByRole("option", { name: /rule$/ }).first()).toBeAttached();
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowDown");
  await expect(picked).toContainText("Plan something in billing-api");
  await page.keyboard.type("bil-34");
  await expect(picked).toContainText("BIL-34");
  await expect(box).toHaveAttribute("aria-activedescendant", (await picked.getAttribute("id")) ?? "none");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/p\/pr0004\/board\?task=/);
  await expect(page.getByRole("dialog")).toContainText("BIL-34");
  // The task stands beside the board and blocks nothing: the search opens above it, and Escape closes one after the other.
  await page.keyboard.press("Control+k");
  await expect(box).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(box).toHaveCount(0);
  await expect(page.getByRole("dialog")).toContainText("BIL-34");
  await expect.poll(() => focused(page)).not.toContain("BODY");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await page.keyboard.press("Control+k");
  await expect(box).toBeFocused();
  await page.keyboard.type("light theme");
  await page.keyboard.press("Enter");
  await expect(page.locator("html")).toHaveClass(/light/);
  await page.keyboard.press("Control+k");
  await expect(box).toBeFocused();
  await page.keyboard.type("nothing is called this");
  await expect(page.getByText("Nothing matches.")).toBeVisible();
  await page.keyboard.press("Control+k");
  await expect(box).toHaveCount(0);
  // The focus comes back a moment after the search is gone.
  await expect.poll(() => focused(page)).not.toContain("BODY");
});

test("a dialog that has just closed does not take the keyboard from the search box", async ({ page }) => {
  await open(page, "/p/pr0004/board");
  const card = page.getByRole("link", { name: /BIL-34/ }).first();
  await card.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog")).toContainText("BIL-34");
  // The search opens in the moment when the dialog is gone and has not given the focus back yet, as on a slow computer.
  await page.evaluate(() => {
    new MutationObserver((_, watch) => {
      if (document.querySelector('[role="dialog"]')) return;
      watch.disconnect();
      document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "k", code: "KeyK", ctrlKey: true, bubbles: true, cancelable: true }));
    }).observe(document.body, { childList: true, subtree: true });
  });
  await page.keyboard.press("Escape");
  const box = page.getByRole("combobox", { name: "Search or run" });
  await expect(box).toBeVisible();
  await page.waitForTimeout(200);
  await expect(box).toBeFocused({ timeout: 1000 });
});

test("the tray opens what is new, and gives the focus back", async ({ page }) => {
  await open(page, "/w/ws0001");
  const bell = page.getByRole("button", { name: /^Notifications/ });
  await expect(bell).toHaveAccessibleName(/new$/);
  await bell.press("Enter");
  await expect(page.getByRole("dialog", { name: "Notifications" })).toBeVisible();
  await page.getByRole("button", { name: "Mark all read" }).press("Enter");
  await expect(bell).toHaveAccessibleName("Notifications");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(bell).toBeFocused();
  await page.reload();
  await expect(bell).toHaveAccessibleName("Notifications");
});

for (const theme of ["dark", "light"] as const) {
  test(`palette and tray fit a small window and can be read, ${theme}`, async ({ page }) => {
    await open(page, "/settings", { width: 640, height: 410 });
    await showTheme(page, theme);
    await page.getByRole("button", { name: /^Notifications/ }).click();
    await page.waitForTimeout(400);
    expect(await cut(page)).toEqual([]);
    expect(await contrast(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await page.keyboard.press("Control+k");
    await page.keyboard.type("bi");
    await expect(page.getByRole("option").first()).toBeVisible();
    await page.waitForTimeout(400);
    expect(await cut(page)).toEqual([]);
    expect(await contrast(page)).toEqual([]);
  });
}

test("with 126 projects every screen stays quick, and the filter is still there after a look at a project", async ({ page }) => {
  await page.goto("/?mock=many#/w/ws0001/overview");
  await expect(page.getByText("20 last active of 126")).toBeVisible();
  await page.getByRole("link", { name: "Show all 126 projects" }).click();
  await expect(page.getByText("126 projects", { exact: true })).toBeVisible();
  const filter = page.getByLabel("Filter projects");
  const began = Date.now();
  await filter.pressSequentially("service-11");
  await expect(page.getByText("10 of 126 projects")).toBeVisible();
  expect(Date.now() - began).toBeLessThan(3000);
  await page.getByRole("table").getByRole("link", { name: "service-118" }).click();
  // The sidebar follows, however many there are.
  await expect(page.getByRole("navigation", { name: "Main" }).getByRole("combobox", { name: "Project" })).toHaveText("service-118");
  await page.goBack();
  await expect(filter).toHaveValue("service-11");
  await page.keyboard.press("Control+k");
  await page.keyboard.type("service-077");
  await expect(page.getByRole("option", { selected: true })).toContainText("service-077");
});

test("the palette does not cover a dialog with something typed in it", async ({ page }) => {
  await open(page, "/p/pr0004/settings");
  await page.getByRole("button", { name: "Edit project" }).click();
  const name = page.getByRole("dialog").getByRole("textbox").first();
  await name.fill("a new name");
  await page.keyboard.press("Control+k");
  await page.waitForTimeout(200);
  await expect(page.getByRole("combobox", { name: "Search or run" })).toHaveCount(0);
  await expect(name).toHaveValue("a new name");
});

test("Enter right after quick typing opens what was typed, also when the tasks come late", async ({ page }) => {
  await page.goto("/?mock=many#/w/ws0001/overview");
  await expect(page.getByText("20 last active of 126")).toBeVisible();
  await spoil(page, { task_board: { wait: 600 } });
  await page.keyboard.press("Control+k");
  await page.keyboard.type("service-077");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "service-077" })).toBeVisible();
  await page.keyboard.press("Control+k");
  await page.keyboard.type("bil-34");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/p\/pr0004\/board\?task=/);
});

test("the palette says when something could not be read", async ({ page }) => {
  await open(page, "/setup");
  await spoil(page, { task_board: { fail: "The database is locked." } });
  await page.keyboard.press("Control+k");
  await page.keyboard.type("bil-34");
  await expect(page.getByRole("alert")).toContainText("could not be read");
  await expect(page.getByText("Nothing matches.")).toHaveCount(0);
});

test("the filter of the projects and the address always say the same", async ({ page }) => {
  await open(page, "/w/ws0001/projects?text=billing");
  const filter = page.getByLabel("Filter projects");
  await expect(filter).toHaveValue("billing");
  await filter.press("End");
  await filter.pressSequentially("-api");
  await expect(page).toHaveURL(/text=billing-api/);
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: /^Projects/ }).click();
  await expect(filter).toHaveValue("");
  await filter.pressSequentially("web");
  await expect(page).toHaveURL(/text=web/);
  await page.goBack();
  await expect(filter).toHaveValue("billing-api");
});

test("in a small window the bell and the search are there without scrolling", async ({ page }) => {
  await open(page, "/p/pr0004/roadmap", { width: 640, height: 410 });
  for (const name of [/^Notifications/, "Find anything", "Pause all"]) {
    await expect(page.getByRole("button", { name })).toBeInViewport({ ratio: 1 });
  }
});

test("one search finds a talk by its answer, a document, a file and words that were not sent", async ({ page }) => {
  await open(page, "/p/pr0004/code");
  const box = page.getByRole("combobox", { name: "Search or run" });
  const find = async (words: string, kind: RegExp) => {
    await page.keyboard.press("Control+k");
    await box.fill(words);
    await expect(page.getByRole("option", { name: kind }).first()).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(box).toHaveCount(0);
  };
  await expect(page.getByRole("heading", { name: "Code" })).toBeVisible();
  await find("readme", /file of billing-api$/);
  await page.keyboard.press("Control+k");
  await box.fill("readme");
  await page.getByRole("option", { name: /file of billing-api$/ }).first().click();
  await expect(page.getByRole("region", { name: /README/i }).first()).toBeVisible();
  await find("branches", /^billing-api: Branches/);
  await page.goto("/#/w/ws0001");
  await page.getByRole("textbox", { name: "What do you want to do?" }).fill("Half of an idea about penguins");
  await find("penguins", /not sent$/);
});
