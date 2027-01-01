import { expect, test } from "@playwright/test";
import { contrast, cut, focused, open, showTheme, slowDown } from "./page";

test("the keyboard alone looks at last week, copies it, and opens a project", async ({ page, context }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await open(page, "/w/ws0001/reports");
  const title = await page.getByRole("heading", { level: 2, name: /week|^Week/i }).textContent();
  const before = page.getByRole("button", { name: "Previous week" });
  await before.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 2, name: /week|^Week/i })).not.toHaveText(title ?? "");
  expect(await focused(page)).toContain("BUTTON");
  await page.getByRole("button", { name: "Copy as Markdown" }).press("Enter");
  await expect(page.getByRole("button", { name: "Copied" })).toBeVisible();
  const text = await page.evaluate(() => navigator.clipboard.readText());
  expect(text).toContain("# Acme Platform, Week of");
  expect(text).toContain("| billing-api |");
  // The project opens at the same week.
  const week = await page.getByRole("heading", { level: 2, name: /week|^Week/i }).textContent();
  await page.getByRole("table").getByRole("link", { name: "billing-api" }).press("Enter");
  await expect(page.getByRole("heading", { level: 2, name: week ?? "" })).toBeVisible();
});

for (const theme of ["dark", "light"] as const) {
  test(`the reports fit a small window and can be read, ${theme}`, async ({ page }) => {
    for (const [route, label] of [["/w/ws0001/reports", "What was done in each project"], ["/p/pr0004/reports", "What was done"]] as const) {
      await open(page, route, { width: 1024, height: 700 });
      await showTheme(page, theme);
      await expect(page.getByRole("table", { name: label, exact: true })).toBeVisible();
      await page.waitForTimeout(400);
      expect(await cut(page)).toEqual([]);
      expect(await contrast(page)).toEqual([]);
    }
  });
}

for (const rate of [1, 8]) {
  test(`a double click goes two weeks back, ${rate} times slower`, async ({ page }) => {
    await open(page, "/w/ws0001/reports");
    await expect(page.getByRole("heading", { level: 2, name: /week|^Week/i })).toBeVisible();
    await slowDown(page, rate);
    const now = new Date();
    const monday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - ((now.getDay() + 6) % 7) - 14);
    const twoBack = [monday.getFullYear(), monday.getMonth() + 1, monday.getDate()].map((n) => String(n).padStart(2, "0")).join("-");
    await page.getByRole("button", { name: "Previous week" }).dblclick();
    await expect.poll(() => new URL(page.url()).hash).toContain(`week=${twoBack}`);
  });
}
