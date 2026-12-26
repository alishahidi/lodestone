import { expect, test } from "@playwright/test";
import { barriers, contrast, showTheme } from "./page";

for (const theme of ["dark", "light"] as const) {
  test(`a newer version is a quiet line, and its dialog fits, ${theme}`, async ({ page }) => {
    await page.setViewportSize({ width: 960, height: 600 });
    await page.goto("/?mock=update#/settings");
    await showTheme(page, theme);
    const line = page.getByRole("button", { name: "Update available" });
    await expect(line).toBeVisible();
    await expect(page.getByRole("dialog")).toBeHidden();
    await expect(page.getByText("0.1.0-alpha.2 is available.")).toBeVisible();
    if (process.env.SHOTS) {
      await page.getByRole("button", { name: "Check now" }).scrollIntoViewIfNeeded();
      await page.screenshot({ path: `test-results/updates-settings-${theme}.png` });
    }
    await line.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Lodestone 0.1.0-alpha.2 is available" });
    await expect(dialog).toBeFocused();
    // All of it is seen in the smallest window. Only the notes scroll.
    expect(await dialog.evaluate((d) => [d.scrollWidth - d.clientWidth, d.scrollHeight - d.clientHeight])).toEqual([0, 0]);
    expect(await contrast(page)).toEqual([]);
    expect(await barriers(page)).toEqual([]);
    if (process.env.SHOTS) await page.screenshot({ path: `test-results/updates-dialog-${theme}.png` });
    await page.keyboard.press("Escape");
    await expect(line).toBeFocused();
    await line.click();
    await dialog.getByRole("button", { name: "Skip this version" }).click();
    await expect(dialog).toBeHidden();
    await expect(line).toBeHidden();
  });
}

test("the first start asks whether it may look for updates, and the keyboard is enough", async ({ page }) => {
  await page.goto("/?mock=newcomer#/w/ws0001");
  const question = page.getByRole("dialog", { name: "Should Lodestone look for updates?" });
  await expect(question).toBeFocused();
  expect(await contrast(page)).toEqual([]);
  expect(await barriers(page)).toEqual([]);
  if (process.env.SHOTS) await page.screenshot({ path: "test-results/updates-question.png" });
  await question.getByRole("button", { name: "Yes, once a day" }).press("Enter");
  await expect(question).toBeHidden();
});
