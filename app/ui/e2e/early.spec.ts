import { expect, test } from "@playwright/test";
import { barriers, contrast, open, showTheme } from "./page";

test.describe("the first start of an early version", () => {
  test.use({ storageState: { cookies: [], origins: [] } });

  test("the notice comes once, and the keyboard is enough", async ({ page }) => {
    await open(page, "/w/ws0001");
    const notice = page.getByRole("dialog", { name: "About this alpha" });
    await expect(notice).toBeVisible();
    await expect(notice).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(notice).toBeHidden();
    await page.reload();
    await expect(page.getByRole("button", { name: "Alpha, about this version" })).toBeVisible();
    await expect(notice).toBeHidden();
  });
});

for (const theme of ["dark", "light"] as const) {
  test(`the sign fits beside the logo and in the narrow sidebar, ${theme}`, async ({ page }) => {
    await open(page, "/w/ws0001");
    await showTheme(page, theme);
    const sign = page.getByRole("button", { name: "Alpha, about this version" });
    const inside = () => sign.evaluate((b) => b.scrollWidth <= b.clientWidth && b.getBoundingClientRect().right <= (b.closest(".side")?.getBoundingClientRect().right ?? 0));
    await expect(sign).toBeVisible();
    expect(await inside()).toBe(true);
    if (process.env.SHOTS) await page.screenshot({ path: `test-results/early-wide-${theme}.png` });
    await page.getByRole("button", { name: "Lodestone, collapse sidebar" }).click();
    await expect.poll(() => page.locator(".side").evaluate((s) => s.clientWidth)).toBeLessThan(50);
    expect(await inside()).toBe(true);
    if (process.env.SHOTS) await page.screenshot({ path: `test-results/early-narrow-${theme}.png` });
    await sign.press("Enter");
    const notice = page.getByRole("dialog", { name: "About this alpha" });
    await expect(notice).toBeVisible();
    expect(await contrast(page)).toEqual([]);
    expect(await barriers(page)).toEqual([]);
    if (process.env.SHOTS) await page.screenshot({ path: `test-results/early-dialog-${theme}.png` });
    await notice.getByRole("button", { name: "Close" }).click();
    await expect(sign).toBeFocused();
  });
}
