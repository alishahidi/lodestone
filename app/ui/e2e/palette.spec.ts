import { expect, test } from "@playwright/test";
import { contrast, cut, focused, open, showTheme } from "./page";

test("the keyboard alone finds a task, a page and an action from any screen", async ({ page }) => {
  await open(page, "/p/pr0004/plan");
  const box = page.getByRole("combobox", { name: "Search or run" });
  const picked = page.getByRole("option", { selected: true });
  await expect(page.getByRole("heading", { name: "billing-api" })).toBeVisible();
  await page.keyboard.press("Control+k");
  await expect(box).toBeFocused();
  await expect(picked).toContainText("Plan something in billing-api");
  // The library is there too, so nothing more comes in at the end.
  await expect(page.getByRole("option", { name: /rule$/ }).first()).toBeAttached();
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowDown");
  await expect(picked).toContainText("Plan something in billing-api");
  await page.keyboard.type("bil-34");
  await expect(picked).toContainText("BIL-34");
  await expect(box).toHaveAttribute("aria-activedescendant", (await picked.getAttribute("id")) ?? "none");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/p\/pr0004\/board\?task=/);
  await expect(page.getByRole("dialog")).toContainText("BIL-34");
  // Another dialog is open: the palette does not cover it.
  await page.keyboard.press("Control+k");
  await expect(box).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await page.keyboard.press("Control+k");
  await page.keyboard.type("light theme");
  await page.keyboard.press("Enter");
  await expect(page.locator("html")).toHaveClass(/light/);
  await page.keyboard.press("Control+k");
  await page.keyboard.type("nothing is called this");
  await expect(page.getByText("Nothing matches.")).toBeVisible();
  await page.keyboard.press("Control+k");
  await expect(box).toHaveCount(0);
  expect(await focused(page)).not.toContain("BODY");
});

test("the tray opens what is new, and gives the focus back", async ({ page }) => {
  await open(page, "/w/ws0001");
  const bell = page.getByRole("button", { name: /^Notifications/ });
  await expect(bell).toHaveAccessibleName(/new$/);
  await bell.press("Enter");
  await expect(page.getByRole("dialog", { name: "Notifications" })).toBeVisible();
  await page.getByRole("button", { name: "Mark all read" }).press("Enter");
  await expect(bell).toHaveAccessibleName("Notifications");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(bell).toBeFocused();
  await page.reload();
  await expect(bell).toHaveAccessibleName("Notifications");
});

for (const theme of ["dark", "light"] as const) {
  test(`palette and tray fit a small window and can be read, ${theme}`, async ({ page }) => {
    await open(page, "/settings", { width: 640, height: 410 });
    await showTheme(page, theme);
    await page.getByRole("button", { name: /^Notifications/ }).click();
    await page.waitForTimeout(400);
    expect(await cut(page)).toEqual([]);
    expect(await contrast(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await page.keyboard.press("Control+k");
    await page.keyboard.type("bi");
    await expect(page.getByRole("option").first()).toBeVisible();
    await page.waitForTimeout(400);
    expect(await cut(page)).toEqual([]);
    expect(await contrast(page)).toEqual([]);
  });
}

test("with 126 projects every screen stays quick, and the filter is still there after a look at a project", async ({ page }) => {
  await page.goto("/?mock=many#/w/ws0001");
  await expect(page.getByText("20 last active of 126")).toBeVisible();
  await page.getByRole("link", { name: "Show all 126 projects" }).click();
  await expect(page.getByText("126 projects", { exact: true })).toBeVisible();
  const filter = page.getByLabel("Filter projects");
  const began = Date.now();
  await filter.pressSequentially("service-11");
  await expect(page.getByText("10 of 126 projects")).toBeVisible();
  expect(Date.now() - began).toBeLessThan(3000);
  await page.getByRole("table").getByRole("link", { name: "service-118" }).click();
  // Far down in the sidebar, and still seen.
  await expect(page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "service-118" })).toBeInViewport();
  await page.goBack();
  await expect(filter).toHaveValue("service-11");
  await page.keyboard.press("Control+k");
  await page.keyboard.type("service-077");
  await expect(page.getByRole("option", { selected: true })).toContainText("service-077");
});
