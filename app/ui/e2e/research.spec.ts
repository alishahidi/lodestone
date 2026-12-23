import { expect, test } from "@playwright/test";
import { contrast, cut, focused, invoke, open, showTheme } from "./page";

// What research found out, on the mock backend, in a real browser.

test("research is found on the overview, changed, and read by a later task", async ({ page }) => {
  await open(page, "/p/pr0004/overview", { width: 1024, height: 700 });
  const row = page.getByRole("button", { name: /BIL-33 Compare ways to keep idempotency keys/ });
  await row.click();
  // Its name is the title of the document, which changes below.
  const drawer = page.getByRole("dialog");
  await expect(drawer).toHaveAccessibleName("Compare ways to keep idempotency keys");
  await expect(drawer.getByRole("cell", { name: "Redis" })).toBeVisible();
  await expect(drawer.getByText(/not opened, only found by a search/)).toBeVisible();
  await drawer.getByRole("button", { name: "Edit" }).click();
  const text = drawer.getByRole("textbox", { name: /BIL-33/ });
  await text.fill("# Keep the keys in PostgreSQL\n\n## In short\n\nFor 48 hours.\n");
  await drawer.getByRole("button", { name: "Save" }).click();
  await expect(drawer.getByText("Version 2")).toBeVisible();
  await drawer.getByRole("button", { name: "History" }).click();
  await expect(drawer.getByRole("button", { name: "Restore version 1" })).toBeVisible();
  await page.keyboard.press("Escape");
  const changed = page.getByRole("button", { name: /BIL-33 Keep the keys in PostgreSQL/ });
  await expect(changed).toContainText("For 48 hours.");
  await expect(changed).toBeFocused();
});

for (const theme of ["light", "dark"] as const) {
  test(`its screens are readable, and nothing sticks out, ${theme}`, async ({ page }) => {
    await open(page, "/p/pr0004/settings", { width: 1024, height: 700 });
    await showTheme(page, theme);
    await expect(page.getByRole("button", { name: "Look on the web" })).toBeVisible();
    await page.getByRole("button", { name: "Pictures for the design review" }).click();
    await page.getByLabel("Pages, one on each line").fill("invoices");
    await expect(page.getByRole("alert")).toBeVisible();
    // A change of the theme fades in.
    await page.waitForTimeout(400);
    expect(await contrast(page)).toEqual([]);
    expect(await cut(page)).toEqual([]);
    await page.evaluate(() => (window.location.hash = "/p/pr0004/board?task=task-33"));
    await page.getByRole("tab", { name: "Result" }).click();
    await expect(page.getByText("Later tasks read it as it is here.")).toBeVisible();
    // The board behind it is dimmed, so only the drawer counts.
    const drawer = page.getByRole("dialog");
    expect(await drawer.evaluate((d) => d.scrollWidth - d.clientWidth)).toBeLessThanOrEqual(0);
  });
}

test("a title without spaces does not push the buttons away", async ({ page }) => {
  await open(page, "/p/pr0004/settings", { width: 1024, height: 700 });
  await page.getByRole("button", { name: "Look on the web" }).waitFor();
  const content = `# ${"A".repeat(190)}\n\n## In short\n\nhttps://acme.example/${"x".repeat(400)}\n`;
  await invoke(page, "research_save", { projectId: "pr0004", documentId: "task-33", content, version: 1 });
  await page.evaluate(() => (window.location.hash = "/p/pr0004/overview"));
  await page.getByRole("button", { name: /BIL-33/ }).click();
  const drawer = page.getByRole("dialog");
  await expect(drawer.getByRole("button", { name: "Close" })).toBeInViewport({ ratio: 1 });
  expect(await drawer.evaluate((d) => d.scrollWidth - d.clientWidth)).toBeLessThanOrEqual(0);
});

test("the settings keep the keyboard after Save, and a long page address inside", async ({ page }) => {
  await open(page, "/p/pr0004/settings", { width: 1024, height: 700 });
  await page.getByRole("button", { name: "Pictures for the design review" }).click();
  await expect(page.getByText(/No pictures are taken before you save/)).toBeVisible();
  await page.getByLabel("Pages, one on each line").fill(`/${"q".repeat(300)}\\`);
  await expect(page.getByRole("alert")).toBeVisible();
  expect(await cut(page)).toEqual([]);
  await page.getByLabel("Pages, one on each line").fill("/invoices");
  await page.getByLabel("Dev server command").fill("npm run dev");
  await page.getByRole("region", { name: "Look and feel" }).getByRole("button", { name: "Save", exact: true }).press("Enter");
  await expect(page.getByText("Saved.")).toBeVisible();
  expect(await focused(page)).toContain("BUTTON");
  await expect(page.getByText(/No pictures are taken/)).toBeHidden();
});
