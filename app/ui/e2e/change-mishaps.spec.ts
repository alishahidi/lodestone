import { expect, test, type Page } from "@playwright/test";
import { invoke, open } from "./page";

const request = "Rename the field amount to amountMinor in billing-api, web-app and shared-lib.";
const W = "ws0001";
/** An approved workspace task whose projects are trusted, made without the screens. */
const made = async (page: Page, text = request) => {
  await open(page, `/w/${W}`);
  await page.locator("#main").waitFor();
  const projects = (await invoke(page, "project_list", { workspaceId: W })) as { project: { id: string; name: string } }[];
  const ids = ["shared-lib", "billing-api", "web-app"].map((n) => projects.find((p) => p.project.name === n)!.project.id);
  const { id } = (await invoke(page, "change_create", { workspaceId: W, request: text, projectIds: ids })) as { id: string };
  await invoke(page, "change_plan", { changeId: id });
  for (const projectId of ids) await invoke(page, "project_trust", { projectId });
  return id;
};
const go = (page: Page, route: string) => page.evaluate((r) => { location.hash = r; }, route);
const finished = async (page: Page, text = request) => {
  const id = await made(page, text);
  const { change } = (await invoke(page, "change_get", { changeId: id })) as { change: { version: number } };
  await invoke(page, "change_approve", { changeId: id, version: change.version });
  await invoke(page, "change_start", { changeId: id });
  await expect.poll(async () => ((await invoke(page, "change_work", { changeId: id })) as { together: unknown }).together, { timeout: 25_000 }).not.toBeNull();
  await go(page, `/w/${W}/changes/${id}?step=review`);
  await expect(page.getByRole("button", { name: "Approve all" })).toBeVisible();
  return id;
};

test("a second, slower click where Approve was does not roll the work back", async ({ page }) => {
  test.setTimeout(60_000);
  await finished(page);
  const approve = page.getByRole("button", { name: "Approve shared-lib" });
  // It waits for the change to be on the screen, and the mouse below waits for nothing.
  await expect(approve).toBeEnabled();
  const box = (await approve.boundingBox())!;
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.click(x, y);
  await expect(page.getByRole("region", { name: "shared-lib", exact: true }).first()).toContainText("approved");
  await page.waitForTimeout(700);
  await page.mouse.click(x, y);
  await page.waitForTimeout(500);
  await expect(page.getByRole("region", { name: "shared-lib", exact: true }).first()).not.toContainText("rolled back");
});

test("the title and the number of tasks of the board can be read at 200% zoom", async ({ page }) => {
  await open(page, `/w/${W}/board`, { width: 640, height: 410 });
  await expect(page.locator("a.task").first()).toBeVisible();
  const title = page.getByRole("heading", { name: "Board", level: 1 });
  expect(await title.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(1);
  expect((await page.getByText(/^\d+ tasks in/).boundingBox())!.width).toBeGreaterThan(20);
});
