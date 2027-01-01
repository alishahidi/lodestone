import { expect, test, type Page } from "@playwright/test";
import { contrast, cut, focused, open, showTheme, trustAll } from "./page";

const request = "Rename the field amount to amountMinor in billing-api, web-app and shared-lib.";
const box = (page: Page) => page.getByLabel("What should change across your projects?");
const describeIt = async (page: Page, size?: { width: number; height: number }) => {
  await open(page, "/w/ws0001/changes/new", size);
  await box(page).fill(request);
  await page.getByRole("checkbox", { name: /^infra/ }).check();
};
const plan = async (page: Page) => {
  await page.getByRole("button", { name: "Plan the workspace task" }).click();
  await expect(page.getByText("about 240k tokens")).toBeVisible();
};
/** The projects of the mock are not trusted yet, so each one is asked about. */
const approveAndStart = async (page: Page) => {
  await page.getByRole("button", { name: "Approve and start" }).click();
  await trustAll(page);
  await expect(page.getByRole("article", { name: /^BIL-/ })).toContainText("Waits for SHA-");
};

for (const size of [{ width: 1280, height: 820 }, { width: 960, height: 640 }, { width: 640, height: 410 }]) {
  test(`a workspace task fits a window of ${size.width} x ${size.height}`, async ({ page }) => {
    await describeIt(page, size);
    expect(await cut(page)).toEqual([]);
    await plan(page);
    await page.getByText("2 criteria, about 100k tokens").click();
    expect(await cut(page)).toEqual([]);
    await approveAndStart(page);
    expect(await cut(page)).toEqual([]);
    await page.getByRole("link", { name: "Plan", exact: true }).click();
    await expect(page.getByText("What comes next")).toBeVisible();
    expect(await cut(page)).toEqual([]);
    await page.getByRole("link", { name: "Back to the overview" }).click();
    await expect(page.getByRole("link", { name: /^Rename amount to amountMinor/ })).toBeVisible();
    // The older parts of the overview cut texts without a title (see "Not done" in the status), so only the list is looked at.
    const own = page.getByRole("region", { name: /^Workspace tasks/ }).locator(".truncate:not([title])");
    expect(await own.evaluateAll((all) => all.filter((e) => e.scrollWidth > e.clientWidth + 1).length)).toBe(0);
    expect(await page.locator("#main").evaluate((m) => m.scrollWidth - m.clientWidth)).toBeLessThanOrEqual(0);
  });
}

test("the keyboard alone describes, plans and approves, and the focus is never lost", async ({ page }) => {
  await open(page, "/w/ws0001/overview");
  await page.getByRole("link", { name: "New workspace task" }).focus();
  await page.keyboard.press("Enter");
  await box(page).focus();
  await page.keyboard.type(request);
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Plan the workspace task" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByText("Claude Code looks into 3 projects")).toBeVisible();
  await expect.poll(() => focused(page)).not.toContain("BODY");
  const approve = page.getByRole("button", { name: "Approve only" });
  await expect(approve).toBeVisible();
  await expect.poll(() => focused(page)).not.toContain("BODY");
  await page.getByRole("button", { name: "Back", exact: true }).focus();
  await page.keyboard.press("Enter");
  await expect(box(page)).toHaveValue(request);
  await expect.poll(() => focused(page)).not.toContain("BODY");
  await page.getByRole("button", { name: "Back to the plan" }).focus();
  await page.keyboard.press("Enter");
  await approve.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Start", exact: true })).toBeVisible();
  await expect.poll(() => focused(page)).not.toContain("BODY");
  await page.getByRole("button", { name: "Start", exact: true }).focus();
  await page.keyboard.press("Enter");
  await trustAll(page, "Enter");
  await expect(page.getByRole("article", { name: /^SHA-/ })).toContainText("in progress");
  await expect.poll(() => focused(page)).not.toContain("BODY");
  // The task is on the board of its project, and knows what it waits for in the other one.
  await page.getByRole("link", { name: /^BIL-/ }).press("Enter");
  await expect(page.getByRole("dialog", { name: "Return amountMinor from the invoice endpoints" })).toContainText(/NeedsSHA-\d+/);
});

test("the keyboard alone reviews the work, and every state of it can be read and fits", async ({ page }) => {
  test.setTimeout(60_000);
  await describeIt(page);
  await plan(page);
  await approveAndStart(page);
  await expect(page.getByText("Verified together: the contract tests passed")).toBeVisible({ timeout: 20_000 });
  await page.getByRole("link", { name: "Finish and review" }).press("Enter");
  const decided = async () => {
    await expect.poll(() => focused(page)).not.toContain("BODY");
    expect(await cut(page)).toEqual([]);
    for (const theme of ["dark", "light"] as const) {
      await showTheme(page, theme);
      await page.waitForTimeout(300);
      expect(await contrast(page)).toEqual([]);
    }
  };
  await expect(page.getByRole("button", { name: "Approve all" })).toBeVisible();
  await decided();
  await page.getByRole("button", { name: "Roll back web-app" }).press("Enter");
  await expect(page.getByText("May not fit together")).toBeVisible();
  await expect(page.getByRole("button", { name: "Undo rollback of web-app" })).toHaveAttribute("aria-disabled", "false", { timeout: 10_000 });
  await page.setViewportSize({ width: 640, height: 410 });
  await decided();
  await page.getByRole("button", { name: "Approve all" }).or(page.getByRole("button", { name: "Approve the remaining 2" })).press("Enter");
  await expect(page.getByText("What comes next")).toBeVisible();
  await decided();
  expect(await page.locator("#main").evaluate((m) => m.scrollWidth - m.clientWidth)).toBeLessThanOrEqual(0);
});

test("the projects are checked together when all tasks are over", async ({ page }) => {
  await describeIt(page);
  await plan(page);
  await approveAndStart(page);
  await expect(page.getByText("Verified together: the contract tests passed")).toBeVisible({ timeout: 20_000 });
  await page.getByText("What was run").click();
  expect(await cut(page)).toEqual([]);
  for (const theme of ["dark", "light"] as const) {
    await showTheme(page, theme);
    await page.waitForTimeout(300);
    expect(await contrast(page)).toEqual([]);
  }
});

for (const theme of ["dark", "light"] as const) {
  test(`every text of a workspace task can be read (${theme})`, async ({ page }) => {
    await describeIt(page);
    await showTheme(page, theme);
    const readable = async () => {
      await page.mouse.move(1, 1);
      await page.waitForTimeout(300);
      expect(await contrast(page)).toEqual([]);
    };
    await readable();
    await plan(page);
    await page.getByText("2 criteria, about 100k tokens").click();
    await readable();
    await approveAndStart(page);
    await readable();
    await page.getByRole("link", { name: "Plan", exact: true }).click();
    await expect(page.getByText("What comes next")).toBeVisible();
    await readable();
  });

  test(`the button to a workspace task can be read under the mouse (${theme})`, async ({ page }) => {
    await open(page, "/w/ws0001/overview");
    await showTheme(page, theme);
    await page.getByRole("link", { name: "New workspace task" }).hover();
    await page.waitForTimeout(300);
    expect((await contrast(page)).filter((text) => text.includes("New workspace task"))).toEqual([]);
  });
}
