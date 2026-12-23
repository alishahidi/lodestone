import { expect, test } from "@playwright/test";
import { contrast, cut, open, showTheme } from "./page";

const route = "/p/pr0004/settings";

test("the keyboard alone changes a limit and a command, and both are still there later", async ({ page }) => {
  await open(page, route);
  const turns = page.getByLabel("Max turns, medium task");
  await turns.focus();
  await page.keyboard.press("ControlOrMeta+A");
  await page.keyboard.type("75");
  await page.keyboard.press("Enter");
  await expect(turns).toBeFocused();
  const test = page.getByLabel("Test", { exact: true });
  await test.focus();
  await page.keyboard.press("m");
  await expect(test).toHaveValue("own");
  await page.keyboard.press("Tab");
  await expect(page.getByLabel("Test: my own command")).toBeFocused();
  await page.keyboard.press("ControlOrMeta+A");
  await page.keyboard.type("make test");
  await page.keyboard.press("Enter");
  await expect(page.getByText("Saved.")).toBeVisible();
  await page.getByRole("tab", { name: "Board" }).click();
  await page.getByRole("tab", { name: "Settings" }).click();
  await expect(turns).toHaveValue("75");
  await expect(page.getByLabel("Test: my own command")).toHaveValue("make test");
});

for (const theme of ["dark", "light"] as const) {
  test(`every setting fits a small window and can be read, ${theme}`, async ({ page }) => {
    await open(page, route, { width: 1024, height: 700 });
    await showTheme(page, theme);
    await page.getByLabel("Build", { exact: true }).selectOption("own");
    await page.getByRole("button", { name: "Full autonomy" }).click();
    await expect(page.getByText("This removes your safety stop")).toBeVisible();
    await page.waitForTimeout(400);
    expect(await cut(page)).toEqual([]);
    expect(await contrast(page)).toEqual([]);
    await page.getByRole("button", { name: "Turn on full autonomy" }).click();
    await expect(page.getByText("Full autonomy is on")).toBeVisible();
    await page.waitForTimeout(400);
    expect(await contrast(page)).toEqual([]);
  });
}
