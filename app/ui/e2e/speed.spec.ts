import { expect, test } from "@playwright/test";

/** Screens with a thousand tasks. How long the window stands still while they open is what a person feels. */
for (const screen of ["board", "roadmap", "graph", "overview", "plan", "reports"]) {
  test(`${screen} opens with a thousand tasks`, async ({ page }) => {
    await page.goto("/?mock=huge#/p/pr0004/settings");
    await expect(page.locator("h1")).toHaveCount(1);
    const stood = await page.evaluate(async (to) => {
      let longest = 0;
      let last = performance.now();
      let isOn = true;
      const look = () => {
        const now = performance.now();
        longest = Math.max(longest, now - last);
        last = now;
        if (isOn) requestAnimationFrame(look);
      };
      requestAnimationFrame(look);
      location.hash = `#/p/pr0004/${to}`;
      await new Promise((r) => setTimeout(r, 3000));
      isOn = false;
      return Math.round(longest);
    }, screen);
    // Here it is under half a second. Beside other tests, and on a slower computer, it takes longer.
    expect(stood).toBeLessThan(2000);
  });
}
