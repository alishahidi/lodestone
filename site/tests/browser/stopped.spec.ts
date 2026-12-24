import { expect, test } from "./support";

test("after Stop motion, a scene that comes into view is there and stays still", async ({ visit }) => {
  const page = await visit();
  await page.click("[data-motion]");
  for (const scene of ["talk", "checks", "supported", "end"]) {
    const canvas = page.locator(`[data-scene=${scene}]`);
    const picture = () => canvas.evaluate((element: HTMLCanvasElement) => element.toDataURL());
    await canvas.scrollIntoViewIfNeeded();
    await page.waitForTimeout(500);
    const first = await picture();
    await page.waitForTimeout(400);
    expect(await picture(), scene).toBe(first);
  }
});
