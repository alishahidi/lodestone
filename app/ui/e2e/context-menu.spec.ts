import { expect, test, type Page } from "@playwright/test";

// The menu of the right mouse button in a real browser: where it opens, what has the keyboard then, and the clipboard.

const menu = (page: Page) => page.getByRole("menu");
const entry = (page: Page, name: string | RegExp) => page.getByRole("menuitem", { name });

test("copies, cuts and pastes in a field and from the page", async ({ page, context }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await page.goto("/#/w/ws0001/library");
  const name = page.getByLabel("Name", { exact: true });
  await expect(name).toHaveValue("Java style");
  await name.click({ button: "right" });
  await entry(page, "Select all").click();
  await name.click({ button: "right" });
  await entry(page, "Cut").click();
  await expect(name).toHaveValue("");
  await expect(name).toBeFocused();
  for (const text of ["Java style", "Java styleJava style"]) {
    await name.click({ button: "right" });
    await entry(page, "Paste").click();
    await expect(name).toHaveValue(text);
  }

  const words = page.getByRole("heading", { name: "Library" });
  await words.selectText();
  await words.click({ button: "right" });
  await entry(page, "Copy").click();
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe("Library");
});

test("a row has its own menu at the pointer, and by keyboard", async ({ page }) => {
  await page.goto("/#/w/ws0001/projects");
  const row = page.getByRole("row", { name: /^billing-api/ });
  // Before the menu: with it, everything else is hidden from a screen reader.
  const at = (await row.boundingBox())!;
  await row.click({ button: "right", position: { x: 300, y: 10 } });
  const box = (await menu(page).boundingBox())!;
  expect(Math.abs(box.x - at.x - 300)).toBeLessThan(8);
  await page.keyboard.press("Escape");
  await expect(menu(page)).toHaveCount(0);

  await row.getByRole("link").focus();
  await page.keyboard.press("Shift+F10");
  await expect(entry(page, "Open").first()).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/#\/p\/\w+$/);
});

test("a task, a link and an item offer what their buttons do", async ({ page }) => {
  await page.goto("/#/w/ws0001/board");
  const card = page.locator("a.task", { hasText: "BIL-" }).first();
  await card.click({ button: "right" });
  await expect(entry(page, "Skip")).toBeVisible();
  await page.keyboard.press("Escape");

  await page.goto("/#/w/ws0001/links");
  await page.getByRole("button", { name: /^web-app calls its API/ }).click({ button: "right" });
  await entry(page, "Delete link").click();
  await expect(page.getByRole("dialog", { name: "Delete this link?" })).toBeVisible();
  await page.getByRole("button", { name: "Keep it" }).click();

  await page.goto("/#/w/ws0001/library");
  await page.getByRole("button", { name: /^Tests/ }).click({ button: "right" });
  await entry(page, "Switch off").click();
  await expect(page.getByRole("button", { name: /^Tests.*off/ })).toBeVisible();
});
