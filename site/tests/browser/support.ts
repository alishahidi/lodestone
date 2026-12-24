import { test as base, expect, type Page } from "@playwright/test";
import { states, type StateName } from "../support/states";

export { expect, states };
export type { Page };

interface Visit {
  /** Opens a state of the site. Its errors, and requests to other servers, fail the test at its end. */
  visit: (state?: StateName, path?: string) => Promise<Page>;
}

export const test = base.extend<Visit>({
  visit: async ({ page }, use) => {
    const problems: string[] = [];
    page.on("pageerror", (error) => problems.push(error.message));
    page.on("console", (message) => {
      if (["error", "warning"].includes(message.type())) problems.push(message.text());
    });
    page.on("request", (request) => {
      const { protocol, hostname } = new URL(request.url());
      if (protocol !== "data:" && hostname !== "localhost") problems.push(`asks another server: ${request.url()}`);
    });
    await use(async (state = "nothing", path = "") => {
      await page.goto(states[state].address + path);
      await page.evaluate(() => document.fonts.ready);
      return page;
    });
    expect(problems).toEqual([]);
  },
});

/** Most tests need no movement, and it would only make them slow. */
export const calm = () => {
  test.use({ contextOptions: { reducedMotion: "reduce" } });
};

/** Goes through the whole page, so that everything that waits for the visitor has begun. */
export async function scrollThrough(page: Page): Promise<void> {
  const height = await page.evaluate(() => document.documentElement.scrollHeight);
  for (let top = 0; top < height; top += 600) {
    await page.evaluate((to) => {
      scrollTo({ top: to, behavior: "instant" });
    }, top);
    await page.waitForTimeout(30);
  }
}
