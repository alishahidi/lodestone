import { expect, test } from "@playwright/test";
import { barriers, contrast, cut, invoke, open } from "./page";

const click = (page: Parameters<typeof invoke>[0], path: string) => invoke(page, "plugin:event|emit", { event: "open:place", payload: { path } });

test("notifications are switched and tried with the keyboard", async ({ page }) => {
  await open(page, "/settings", { width: 960, height: 600 });
  const row = page.getByRole("region", { name: "Notifications" });
  const toggle = row.getByRole("button", { name: "Desktop notifications" });
  await row.getByRole("button", { name: "Try it" }).press("Enter");
  await expect(row.getByRole("status")).toHaveText("One was sent. Look at your desktop.");
  await page.keyboard.press("Tab");
  await expect(toggle).toBeFocused();
  await page.keyboard.press("Space");
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
  await expect(toggle).toHaveText("Off");
  await page.screenshot({ path: test.info().outputPath("settings.png") });
  expect(await cut(page)).toEqual([]);
  expect(await barriers(page)).toEqual([]);
  expect(await contrast(page)).toEqual([]);
});

test("a desktop without notifications says so", async ({ page }) => {
  await page.addInitScript(() => history.replaceState(null, "", `?mock=silent${location.hash}`));
  await open(page, "/settings");
  await expect(page.getByText("This desktop does not show notifications.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Try it" })).toBeDisabled();
});

test("a click on a notification opens the task, also over another screen", async ({ page }) => {
  await open(page, "/w/ws0001/live");
  await expect(page.getByRole("heading", { name: "Live" })).toBeVisible();
  const board = (await invoke(page, "task_board", { projectId: "pr0004" })) as { tasks: { id: string; key: string }[] };
  const task = board.tasks[0]!;
  await click(page, "https://acme.example");
  await click(page, `/p/pr0004/board?task=${task.id}`);
  await expect(page.getByRole("dialog")).toContainText(task.key);
  expect(page.url()).toContain(`#/p/pr0004/board?task=${task.id}`);
});
