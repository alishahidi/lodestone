import { expect, test, type Locator, type Page } from "@playwright/test";
import { barriers, contrast, open } from "./page";

const MERGE = "merge develop into this branch, tell me what this changed and is it safe, and also test it";
const box = (page: Page) => page.getByRole("textbox", { name: /What do you want to/ });
const trust = (page: Page) => page.getByRole("dialog").getByRole("button", { name: "Trust and run" }).click();
const card = (page: Page) => page.getByRole("region", { name: "What Claude Code understood" });
/** Whether all of it can be seen and pressed: inside the window, and with nothing above it. */
const inSight = (button: Locator) =>
  button.evaluate((b) => {
    const { left, right, top, bottom } = b.getBoundingClientRect();
    const isOnTop = (y: number) => b.contains(document.elementFromPoint((left + right) / 2, y));
    return top >= 0 && bottom <= window.innerHeight && isOnTop(top + 3) && isOnTop(bottom - 3);
  });

for (const [name, size, mode] of [["a small window", { width: 960, height: 600 }, ""], ["long names", { width: 1440, height: 900 }, "?mock=long"]] as const) {
  test(`Start stays in sight with ${name}, and the rest scrolls`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto(`/${mode}#/w/ws0001`);
    await box(page).fill(MERGE);
    await page.getByRole("button", { name: "Do it", exact: true }).click();
    const start = page.getByRole("button", { name: "Start", exact: true });
    await expect(card(page).getByLabel("The merge")).toBeVisible();
    await expect(start).toBeEnabled();
    expect(await inSight(start)).toBe(true);
    const dock = page.locator(".dock");
    expect(await dock.evaluate((d) => d.scrollHeight > d.clientHeight)).toBe(true);
    await dock.evaluate((d) => d.scrollTo(0, d.scrollHeight));
    expect(await inSight(start)).toBe(true);
    // What stands below it can be reached.
    expect(await inSight(page.getByRole("button", { name: "Show the whole prompt" }))).toBe(true);
    expect(await barriers(page)).toEqual([]);
    expect(await contrast(page)).toEqual([]);
    if (process.env.SHOTS) await page.screenshot({ path: `test-results/box-start-${size.width}.png` });
  });
}

test.describe("the first start in a small window", () => {
  test.use({ storageState: { cookies: [], origins: [] } });
  test("the button of the notice stays in sight", async ({ page }) => {
    await open(page, "/w/ws0001", { width: 960, height: 600 });
    const notice = page.getByRole("dialog", { name: "About this alpha" });
    await expect(notice).toBeVisible();
    await notice.evaluate((d) => Promise.all(d.getAnimations().map((a) => a.finished)));
    expect(await inSight(notice.getByRole("button", { name: "Got it" }))).toBe(true);
    await notice.evaluate((d) => d.scrollTo(0, d.scrollHeight));
    expect(await inSight(notice.getByRole("button", { name: "Got it" }))).toBe(true);
    if (process.env.SHOTS) await page.screenshot({ path: "test-results/box-notice-960.png" });
  });
});

test("a press right after the last letter begins, also when the words name another project", async ({ page }) => {
  await open(page, "/w/ws0001");
  const project = page.getByRole("region", { name: "What do you want to do?" }).getByRole("combobox", { name: "Project" });
  await project.click();
  await page.getByRole("option", { name: "web-app" }).click();
  await box(page).fill("Round the total up like in billing-api");
  await box(page).press("Control+Enter");
  // It says at once that it works, and the project of the box stays.
  await expect(page.getByText("Looking what belongs to your words")).toBeVisible();
  await trust(page);
  await expect(page).toHaveURL(/\/p\/pr0005\/request\//);
});

test("words that begin with a project go there, and one click goes back", async ({ page }) => {
  await open(page, "/w/ws0001");
  const region = page.getByRole("region", { name: "What do you want to do?" });
  const project = region.getByRole("combobox", { name: "Project" });
  const before = (await project.textContent()) ?? "";
  const other = before.includes("web-app") ? "billing-api" : "web-app";
  await box(page).fill(`In ${other}, round the total up`);
  await expect(project).toContainText(other);
  expect(await barriers(page)).toEqual([]);
  await region.getByRole("button", { name: /^Back to/ }).click();
  await expect(project).toHaveText(before);
  await expect(region.getByRole("button", { name: `Name ${other} too` })).toBeVisible();
});

test("who writes when the work ends goes on writing, and no letter is lost", async ({ page }) => {
  await open(page, "/p/pr0004");
  await box(page).fill("Fix the rounding of the totals");
  await page.getByRole("button", { name: "Do it", exact: true }).click();
  await trust(page);
  const writes = page.getByRole("textbox", { name: "Write while it works" });
  await writes.fill("begin end");
  // In the middle of what stands there, so that the place counts too.
  await writes.evaluate((t: HTMLTextAreaElement) => (t.focus(), t.setSelectionRange(6, 6)));
  let typed = "";
  await expect(async () => {
    const words = `w${typed.length} `;
    await page.keyboard.type(words);
    typed += words;
    expect(await writes.count()).toBe(0);
  }).toPass({ timeout: 20_000, intervals: [60] });
  await page.keyboard.type("last ");
  await expect(box(page)).toBeFocused();
  await expect(box(page)).toHaveValue(`begin ${typed}last end`);
});

test("a talk says that its change was taken out again, and that it is back", async ({ page }) => {
  await open(page, "/p/pr0004");
  await box(page).fill("Fix the rounding of the totals");
  await page.getByRole("button", { name: "Do it", exact: true }).click();
  await trust(page);
  const isIn = page.getByText("It is in your folder, not committed");
  await expect(isIn).toBeVisible({ timeout: 15_000 });
  await page.getByRole("button", { name: "Take it out again" }).click();
  await expect(page.getByText("You took it out again. It is not in your folder.")).toBeVisible();
  await expect(isIn).toHaveCount(0);
  await page.getByRole("button", { name: "Put it back in my folder" }).click();
  await expect(isIn).toBeVisible();
});

test("a talk says that its plan was approved, and that the tasks run", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/?mock=working#/p/pr0004");
  await box(page).fill("/plan A dark theme");
  await page.getByRole("button", { name: "Plan it", exact: true }).click();
  await trust(page);
  const line = page.getByRole("region", { name: "What was said and done" });
  await expect(line.getByText("Write a plan: this needs you")).toBeVisible();
  await page.getByRole("radio", { name: /Medium/ }).click();
  await page.getByRole("button", { name: "Draft the tasks" }).click();
  await page.getByRole("button", { name: "Approve and start" }).click();
  await expect(line.getByText("You approved it. Its tasks run now.")).toBeVisible();
  await expect(line.getByText("Write a plan: this needs you")).toHaveCount(0);
  await expect(line.getByRole("link", { name: "Open the board" })).toBeVisible();
});
