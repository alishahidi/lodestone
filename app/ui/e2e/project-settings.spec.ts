import { expect, test } from "@playwright/test";
import { contrast, cut, open, spoil, showTheme, slowDown, choose } from "./page";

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
  await page.keyboard.press("Enter");
  await expect(test).toContainText("My own command");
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
    await choose(page, page.getByLabel("Build", { exact: true }), "My own command");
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

test("a setting that is changed again while it is saved ends as the user left it", async ({ page }) => {
  await open(page, "/p/pr0004/settings");
  const turns = page.getByLabel("Max turns, medium task");
  await expect(turns).toHaveValue("60");
  await spoil(page, { project_update_settings: { wait: 300 } });
  await turns.fill("600");
  await turns.press("Enter");
  await turns.fill("60");
  await turns.press("Enter");
  const planning = page.getByLabel("Planning", { exact: true });
  await expect(planning).toContainText("opus");
  await planning.focus();
  // Its list opens at what is chosen.
  const next = async () => {
    for (const key of ["Enter", "ArrowDown", "Enter"]) await page.keyboard.press(key);
  };
  await next();
  await page.waitForTimeout(80);
  await expect(planning).toContainText("sonnet");
  await next();
  const web = page.getByRole("button", { name: "Look on the web" });
  await expect(web).toHaveAttribute("aria-pressed", "true");
  await web.click();
  await expect(web).toHaveAttribute("aria-pressed", "false");
  await web.click();
  await page.waitForTimeout(2300);
  await expect(turns).toHaveValue("60");
  await expect(planning).toContainText("haiku");
  await expect(web).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("tab", { name: "Board" }).click();
  await page.getByRole("tab", { name: "Settings" }).click();
  await expect(planning).toContainText("haiku");
  await expect(turns).toHaveValue("60");
});

test("a setting that could not be saved is said, also on another tab, and Escape takes the message away", async ({ page }) => {
  await open(page, "/p/pr0004/settings");
  const turns = page.getByLabel("Max turns, medium task");
  await expect(turns).toBeVisible();
  await spoil(page, { project_update_settings: { wait: 200, fail: "The disk is full." } });
  await turns.fill("70");
  await turns.press("Enter");
  await expect(page.getByText("It was not changed. The disk is full.")).toBeVisible();
  await expect(turns).toHaveValue("70");
  await turns.press("Escape");
  await expect(turns).toHaveValue("60");
  await expect(page.getByText("The disk is full.")).toHaveCount(0);
  await turns.fill("75");
  await page.getByRole("tab", { name: "Board" }).click();
  await expect(page.getByText("A setting was not changed. The disk is full.")).toBeVisible();
});

test("a setting that fails while the next screen opens is said there too", async ({ page }) => {
  await open(page, "/p/pr0004/settings");
  const turns = page.getByLabel("Max turns, medium task");
  await expect(turns).toBeVisible();
  await spoil(page, { project_update_settings: { fail: "The disk is full." } });
  await slowDown(page, 10);
  await turns.fill("75");
  await page.getByRole("tab", { name: "Board" }).click();
  await expect(page.getByText("A setting was not changed. The disk is full.")).toBeVisible({ timeout: 20_000 });
});
