import { expect, test } from "@playwright/test";
import { contrast, cut, invoke, open, showTheme } from "./page";

test("the roadmap opens a task over it, and gives the keyboard back", async ({ page }) => {
  await open(page, "/p/pr0004/roadmap");
  await expect(page.getByRole("region", { name: "Timeline" })).toBeVisible();
  const task = page.getByRole("link", { name: /BIL-32/ });
  await task.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog")).toContainText("BIL-32");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page).toHaveURL(/#\/p\/pr0004\/roadmap$/);
  await expect(task).toBeFocused();
});

test("a new plan stands on the roadmap as not started, without a date", async ({ page }) => {
  await open(page, "/p/pr0004");
  await expect(page.getByRole("tab", { name: "Plan" })).toBeVisible();
  const projectId = "pr0004";
  await invoke(page, "plan_size_request", { projectId, request: "Bill in several currencies" });
  await invoke(page, "plan_set_size", { projectId, size: "medium" });
  await invoke(page, "plan_write_roadmap", { projectId });
  const plan = (await invoke(page, "plan_documents", { projectId })) as { roadmap_version: number };
  await invoke(page, "plan_approve", { projectId, roadmapVersion: plan.roadmap_version });
  await page.getByRole("tab", { name: "Plan" }).first().click();
  await page.getByRole("link", { name: /^Board/ }).click();
  await page.getByRole("button", { name: "Time", exact: true }).click();
  const rows = page.getByRole("region", { name: "Timeline" }).getByRole("listitem");
  await expect(rows).toHaveCount(5);
  await expect(rows.first()).toContainText("done");
  await expect(rows.last()).toContainText("Not started");
  await expect(rows.last().locator("[aria-hidden]")).toHaveCount(0);
});

for (const theme of ["dark", "light"] as const) {
  test(`the roadmap fits a small window and can be read, ${theme}`, async ({ page }) => {
    await open(page, "/p/pr0004/roadmap", { width: 1024, height: 700 });
    await showTheme(page, theme);
    const timeline = page.getByRole("region", { name: "Timeline" });
    await expect(timeline).toBeVisible();
    await page.waitForTimeout(400);
    expect(await cut(page)).toEqual([]);
    expect(await contrast(page)).toEqual([]);
    // The marks have room, and the bars stay on the axis.
    const boxes = await timeline.locator("span.whitespace-nowrap").evaluateAll((all) => all.map((e) => e.getBoundingClientRect()).map((b) => [b.left, b.right]));
    boxes.slice(1).forEach(([left], i) => expect(left).toBeGreaterThan(boxes[i]![1]!));
    const right = await timeline.evaluate((e) => e.getBoundingClientRect().right);
    for (const [, end] of boxes) expect(end).toBeLessThanOrEqual(right);
  });
}
