import { expect, test } from "@playwright/test";
import { contrast, cut, open, showTheme } from "./page";

test("the board of the workspace: filter, open a task with the keyboard, and come back to its card", async ({ page }) => {
  await open(page, "/w/ws0001");
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Board" }).click();
  await expect(page.getByRole("heading", { name: "Board", level: 1 })).toBeVisible();
  await expect(page.getByRole("navigation", { name: "Breadcrumb" })).toContainText("Board");
  const keys = () => page.locator("a.task b").allTextContents();
  const all = await keys();
  expect(new Set(all.map((k) => k.split("-")[0])).size, "tasks of several projects").toBeGreaterThan(1);

  await page.getByLabel("Filter tasks").fill("bil-32");
  await expect.poll(keys).toEqual(["BIL-32"]);
  const card = page.getByRole("link", { name: /BIL-32/ });
  await card.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog")).toContainText("BIL-32");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  // Still the board of the workspace, with the filter and the focus where they were.
  await expect(page).toHaveURL(/#\/w\/ws0001\/board$/);
  await expect(page.getByLabel("Filter tasks")).toHaveValue("bil-32");
  await expect(card).toBeFocused();
});

test("on the board of the workspace a task changes places inside its project", async ({ page }) => {
  await open(page, "/w/ws0001/board");
  const list = page.getByRole("list", { name: /^To do in .*Payment reminders$/ });
  const keys = () => list.locator("b").allTextContents();
  await expect.poll(keys).toEqual(["BIL-41", "BIL-43"]);
  await list.getByRole("link").last().focus();
  await page.keyboard.press("Alt+ArrowUp");
  await expect.poll(keys).toEqual(["BIL-43", "BIL-41"]);
  await expect(list.getByRole("link").first()).toBeFocused();
});

for (const theme of ["dark", "light"] as const) {
  test(`the board of the workspace fits a small window and can be read, ${theme}`, async ({ page }) => {
    await open(page, "/w/ws0001/board", { width: 1024, height: 700 });
    await showTheme(page, theme);
    await expect(page.locator("a.task").first()).toBeVisible();
    // A change of the theme fades in.
    await page.waitForTimeout(400);
    expect(await cut(page)).toEqual([]);
    expect(await contrast(page)).toEqual([]);
  });
}
