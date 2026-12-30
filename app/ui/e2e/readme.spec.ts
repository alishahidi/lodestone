import { expect, test, type Page } from "@playwright/test";
import { choose, trustAll } from "./page";

// Makes the pictures of the README, not part of CI: `README_SHOTS=1 pnpm exec playwright test readme`.
const dir = "../../docs/images";

test.skip(!process.env.README_SHOTS, "set README_SHOTS=1 to make the pictures of the README");
test.use({ deviceScaleFactor: 2 });

for (const theme of ["Dark", "Light"]) {
  const open = async (page: Page, route: string, mock = "") => {
    await page.setViewportSize({ width: 1040, height: 760 });
    await page.addInitScript(() => localStorage.setItem("lodestone.lastWorkspace", "ws0001"));
    await page.goto(`/${mock && `?mock=${mock}`}#/settings`);
    await page.getByRole("button", { name: theme, exact: true }).click();
    await page.evaluate((r) => (window.location.hash = r), route);
  };
  /** A part of the window, `top` pixels from its upper edge, so that the words can be read at half the width. */
  const part = async (page: Page, name: string, left: number, top: number, width = 720) => {
    await page.mouse.move(0, 0);
    await page.waitForTimeout(400);
    await page.screenshot({ path: `${dir}/${name}-${theme.toLowerCase()}.png`, clip: { x: left, y: top, width, height: (width * 5) / 8 } });
  };

  test(`live, ${theme}`, async ({ page }) => {
    await open(page, "/w/ws0001/live");
    await page.setViewportSize({ width: 1280, height: 800 });
    await expect(page.getByRole("article", { name: /live$/ })).toHaveCount(3);
    await expect(page.getByRole("article", { name: "BIL-32 live" }).getByRole("log")).toContainText("Claude");
    await part(page, "live", 0, 0, 1280);
  });

  test(`understood, ${theme}`, async ({ page }) => {
    await open(page, "/p/pr0004");
    await page.getByRole("textbox", { name: /What do you want to build/ }).fill("merge develop into this branch, tell me what changed and if it is safe, and test it");
    await page.getByRole("button", { name: "Do it", exact: true }).click();
    await page.getByRole("button", { name: "Start", exact: true }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Trust and run" }).click();
    await expect(page.getByRole("region", { name: "This needs you" })).toBeVisible({ timeout: 20_000 });
    await part(page, "understood", 200, 0, 840);
  });

  test(`ask, ${theme}`, async ({ page }) => {
    await open(page, "/w/ws0001", "ask");
    await expect(page.getByRole("button", { name: "Allow once" }).first()).toHaveAttribute("aria-disabled", "false");
    await part(page, "ask", 200, 0, 840);
  });

  test(`review, ${theme}`, async ({ page }) => {
    await open(page, "/w/ws0001/changes/new");
    await page.getByLabel("What should change across your projects?").fill("Rename the field amount to amountMinor across billing-api, the web app and shared-lib.");
    await page.getByRole("button", { name: "Plan the workspace task" }).click();
    await page.getByRole("button", { name: "Approve only" }).click();
    await page.getByRole("button", { name: "Start", exact: true }).click();
    await trustAll(page);
    await page.getByRole("link", { name: "Finish and review" }).click({ timeout: 25_000 });
    await expect(page.getByRole("region", { name: /^Diff of / }).first()).toBeVisible();
    await expect(page.getByText("Verified together: the contract tests passed")).toBeVisible({ timeout: 20_000 });
    await part(page, "review", 200, 50, 824);
  });

  test(`budget, ${theme}`, async ({ page }) => {
    await open(page, "/w/ws0001/budget");
    await expect(page.getByText("1.24M tokens today, about $9.80")).toBeVisible();
    await part(page, "budget", 200, 50, 824);
  });
}
