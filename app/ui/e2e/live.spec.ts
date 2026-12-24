import { expect, test } from "@playwright/test";
import { barriers, contrast, cut, open } from "./page";

const billing = "/p/pr0004";

test("a task that ends at once and the one after it both stay on Live until they are closed", async ({ page }) => {
  await page.goto(`/?mock=quick#/w/ws0001/live`);
  await expect(page.getByText(/Start an approved plan/)).toBeVisible();
  await page.goto(`/?mock=quick#${billing}`);
  await page.getByRole("button", { name: "Resume project" }).click();
  await page.getByRole("link", { name: /^Live/ }).click();
  // It ended before Live was open.
  const first = page.getByRole("article", { name: "BIL-1 live" });
  await expect(first).toContainText("Done. Its commit is 4f1c2ab.");
  await expect(first).toContainText("BIL-2 runs now.");
  await expect(first.getByRole("log")).toBeVisible();
  const second = page.getByRole("article", { name: "BIL-2 live" });
  await expect(second.getByRole("button", { name: "Pause BIL-2" })).toBeVisible();
  const places = () => page.getByRole("article").evaluateAll((all) => all.map((one) => one.getAttribute("aria-label")));
  expect(await places()).toEqual(["BIL-2 live", "BIL-1 live"]);
  // A reader in the log of BIL-2 is not disturbed when it ends.
  const log = second.getByRole("log");
  await expect(log.locator(".ln").nth(5)).toBeVisible();
  await log.focus();
  await log.evaluate((el) => {
    el.style.maxHeight = "60px";
    el.scrollTop = 20;
  });
  await expect(second).toContainText("Done. Its commit is", { timeout: 10_000 });
  await expect(log).toBeFocused();
  expect(await log.evaluate((el) => el.scrollTop)).toBe(20);
  await expect(page.getByRole("heading", { name: "Last tasks" })).toBeVisible({ timeout: 10_000 });
  await expect(page.getByRole("article")).toHaveCount(3);
  await expect(page.getByRole("article", { name: "BIL-3 live" })).toContainText("The plan is finished.");
  expect(await places()).toEqual(["BIL-3 live", "BIL-2 live", "BIL-1 live"]);
  await page.getByRole("button", { name: "Close BIL-3" }).press("Enter");
  await expect(second).toBeFocused();
  await expect(page.getByRole("article")).toHaveCount(2);
});

for (const [width, height] of [[1280, 820], [1024, 700], [640, 410]] as const)
  test(`the last tasks can be read and used at ${width} x ${height}`, async ({ page }) => {
    await open(page, billing, { width, height });
    await page.goto(`/?mock=quick#${billing}`);
    await page.getByRole("button", { name: "Resume project" }).click();
    await page.getByRole("link", { name: /^Live/ }).click();
    await expect(page.getByRole("heading", { name: "Last tasks" })).toBeVisible({ timeout: 15_000 });
    expect(await cut(page)).toEqual([]);
    expect(await barriers(page)).toEqual([]);
    expect(await contrast(page)).toEqual([]);
    for (const log of await page.getByRole("log").all()) expect((await log.boundingBox())!.height).toBeGreaterThan(80);
  });
