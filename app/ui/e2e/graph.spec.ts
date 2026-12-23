import { expect, test } from "@playwright/test";
import { contrast, cut, open, showTheme } from "./page";

test("the graph opens a task over it with the keyboard, and gives the focus back", async ({ page }) => {
  await open(page, "/p/pr0004/graph");
  await expect(page.getByText("Critical path: 3 tasks, about 180k tokens left")).toBeVisible();
  const task = page.getByRole("link", { name: /^BIL-34/ });
  await task.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog")).toContainText("BIL-34");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page).toHaveURL(/#\/p\/pr0004\/graph$/);
  await expect(task).toBeFocused();
});

for (const theme of ["dark", "light"] as const) {
  test(`the graph fits a small window and can be read, ${theme}`, async ({ page }) => {
    await open(page, "/p/pr0004/graph", { width: 1024, height: 700 });
    await showTheme(page, theme);
    await page.getByRole("button", { name: /^Show \d+ finished$/ }).click();
    await page.waitForTimeout(400);
    expect(await cut(page)).toEqual([]);
    expect(await contrast(page)).toEqual([]);
  });
}
