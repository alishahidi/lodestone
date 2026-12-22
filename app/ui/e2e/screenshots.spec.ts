import { expect, test, type Page } from "@playwright/test";

// Design review helper, not part of CI: `SHOTS=1 pnpm exec playwright test screenshots`.
// Writes one PNG per screen and theme to $SHOTS_DIR (default: test-results/shots).
const dir = process.env.SHOTS_DIR ?? "test-results/shots";

test.skip(!process.env.SHOTS, "set SHOTS=1 to take design screenshots");

async function shot(page: Page, name: string) {
  await page.waitForLoadState("networkidle");
  await page.waitForTimeout(250);
  await page.screenshot({ path: `${dir}/${name}.png` });
}

async function setTheme(page: Page, light: boolean) {
  await page.evaluate((l) => {
    document.documentElement.classList.toggle("light", l);
    document.documentElement.classList.toggle("dark", !l);
  }, light);
}

for (const light of [false, true]) {
  const suffix = light ? "-light" : "";

  test(`screens${suffix}`, async ({ page }) => {
    await page.goto("/#/workspaces");
    await expect(page.getByRole("heading", { name: "Workspaces" })).toBeVisible();
    await setTheme(page, light);
    await shot(page, `01-workspaces${suffix}`);

    await page.getByRole("link", { name: "Personal" }).first().click();
    await expect(page.getByText("lodestone", { exact: true }).first()).toBeVisible();
    await setTheme(page, light);
    await shot(page, `02-workspace-home${suffix}`);

    await page.getByRole("button", { name: /New project/ }).click();
    await shot(page, `03-new-project${suffix}`);
    await page.keyboard.press("Escape");

    await page.getByRole("link", { name: /lodestone/ }).first().click();
    await expect(page.getByRole("tab", { name: "Overview" })).toBeVisible();
    await shot(page, `04-project${suffix}`);

    await page.getByRole("tab", { name: "Board" }).click();
    await shot(page, `05-project-board${suffix}`);

    await page.goto("/#/setup");
    await setTheme(page, light);
    await shot(page, `06-setup${suffix}`);

    await page.goto("/#/settings");
    await setTheme(page, light);
    await shot(page, `07-settings${suffix}`);

    await page.goto("/#/debug");
    await setTheme(page, light);
    await shot(page, `10-debug${suffix}`);
  });
}

test("empty and setup states", async ({ page }) => {
  await page.goto("/?mock=empty#/workspaces");
  await expect(page.getByText("No workspaces yet")).toBeVisible();
  await shot(page, "08-workspaces-empty");

  await page.goto("/?mock=setup#/setup");
  await expect(page.getByText(/was not found/)).toBeVisible();
  await shot(page, "09-setup-missing");
});
