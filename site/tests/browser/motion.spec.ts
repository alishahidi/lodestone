import { expect, type Page, test } from "./support";

const picture = (page: Page, scene: string) =>
  page.locator(`[data-scene=${scene}]`).evaluate((canvas: HTMLCanvasElement) => canvas.toDataURL());
const isPainted = (page: Page, scene: string) =>
  page.locator(`[data-scene=${scene}]`).evaluate((canvas: HTMLCanvasElement) => {
    // From a copy that is made to be read. Reading the page's own canvas again and again makes Chromium warn.
    const copy = new OffscreenCanvas(canvas.width, canvas.height).getContext("2d", { willReadFrequently: true });
    copy?.drawImage(canvas, 0, 0);
    const pixels = copy?.getImageData(0, 0, canvas.width, canvas.height).data ?? [];
    return pixels.some((value) => value > 0);
  });

test("the checks move until the visitor stops them, and the choice is kept", async ({ visit }) => {
  const page = await visit();
  await page.locator("[data-scene=checks]").scrollIntoViewIfNeeded();
  const first = await picture(page, "checks");
  await expect.poll(() => picture(page, "checks")).not.toBe(first);
  await page.click("[data-motion]");
  await expect(page.locator("[data-motion]")).toHaveText("Start motion");
  await page.waitForTimeout(150);
  const stopped = await picture(page, "checks");
  await page.waitForTimeout(400);
  expect(await picture(page, "checks")).toBe(stopped);
  await page.reload();
  await expect(page.locator("[data-motion]")).toHaveText("Start motion");
});

test("the tasks of Live go on by themselves until one asks", async ({ visit }) => {
  const page = await visit();
  await page.locator("[data-live]").scrollIntoViewIfNeeded();
  await expect(page.locator("[data-run-question]")).toBeVisible({ timeout: 12_000 });
  await expect(page.locator("[data-live-told]")).toContainText("BIL-32 asks to run");
});

test.describe("with less motion", () => {
  test.use({ contextOptions: { reducedMotion: "reduce" } });

  test("every picture is there at once, also after a new size", async ({ page, visit }) => {
    await visit();
    await expect(page.locator("[data-motion]")).toHaveText("Start motion");
    const size = page.viewportSize() ?? { width: 1280, height: 800 };
    await page.setViewportSize({ ...size, width: size.width - 40 });
    await page.waitForTimeout(300);
    for (const scene of ["hero", "talk", "checks", "supported", "end"]) {
      await page.locator(`[data-scene=${scene}]`).scrollIntoViewIfNeeded();
      await expect.poll(() => isPainted(page, scene), { message: scene }).toBe(true);
    }
    const before = await picture(page, "end");
    await page.waitForTimeout(200);
    expect(await picture(page, "end")).toBe(before);
  });

  test("the visitor can start the motion, and the choice is kept", async ({ page, visit }) => {
    await visit();
    await page.click("[data-motion]");
    await expect(page.locator("[data-motion]")).toHaveText("Stop motion");
    const checks = page.locator("[data-scene=checks]");
    await checks.scrollIntoViewIfNeeded();
    const first = await picture(page, "checks");
    await expect.poll(() => picture(page, "checks")).not.toBe(first);
    await page.reload();
    await expect(page.locator("[data-motion]")).toHaveText("Stop motion");
    await checks.scrollIntoViewIfNeeded();
    const second = await picture(page, "checks");
    await expect.poll(() => picture(page, "checks")).not.toBe(second);
  });
});
