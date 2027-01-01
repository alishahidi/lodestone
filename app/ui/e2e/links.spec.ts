import { expect, test, type Page } from "@playwright/test";
import { contrast, cut, focused, open as goTo, showTheme } from "./page";

const open = async (page: Page, size?: { width: number; height: number }) => {
  await goTo(page, "/w/ws0001/links", size);
  await expect(page.getByRole("button", { name: /^billing-api, running/ })).toBeVisible();
};

for (const size of [{ width: 1280, height: 820 }, { width: 960, height: 640 }, { width: 640, height: 410 }]) {
  test(`the links fit a window of ${size.width} x ${size.height}`, async ({ page }) => {
    await open(page, size);
    expect(await cut(page)).toEqual([]);
    await page.getByRole("button", { name: "Detect again" }).click();
    await expect(page.getByText(/^2 links found/)).toBeVisible();
    // In a small window the links of a project cover the map, until they are closed.
    const beside = page.getByRole("region", { name: "Links of billing-api" });
    if (!(await beside.isVisible())) await page.getByRole("button", { name: /^billing-api, running/ }).click();
    await page.getByRole("button", { name: /^web-app calls its API/ }).click();
    expect(await cut(page)).toEqual([]);
    // Every project of the map can be reached, also when the map scrolls.
    for (const name of [/^docs-site, completed/, /^mobile, planning/]) {
      const close = page.getByRole("button", { name: "Close", exact: true });
      if (await close.isVisible()) await close.click();
      await page.getByRole("button", { name }).click();
      await expect(page.getByRole("button", { name })).toHaveAttribute("aria-pressed", "true");
    }
  });
}

test("three columns of projects are seen whole in the usual window", async ({ page }) => {
  await open(page);
  const map = page.getByRole("region", { name: "Map of the projects" });
  expect(await map.evaluate((m) => m.scrollWidth - m.clientWidth)).toBeLessThanOrEqual(0);
});

test("the keyboard alone keeps a link, writes its note and deletes it, and the focus is never lost", async ({ page }) => {
  await open(page);
  const press = async (name: string | RegExp, key = "Enter") => {
    await page.getByRole("button", { name }).focus();
    await page.keyboard.press(key);
  };
  await press(/^Keep link: mobile calls/);
  await expect(page.getByRole("button", { name: /^mobile calls its API/ })).toHaveAttribute("aria-pressed", "true");
  await expect.poll(() => focused(page)).not.toContain("BODY");
  const note = page.getByLabel(/^Contract note:/);
  await note.focus();
  await page.keyboard.type("Prices are whole cents.");
  await press("Save note");
  await expect(page.getByText("not saved")).toHaveCount(0);
  await expect(note).toBeFocused();
  await press("Choose tasks");
  await expect(page.getByLabel("Find a task")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: "Choose tasks" })).toBeFocused();
  await press(/^Delete the link about/);
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: /^mobile calls its API/ })).toHaveCount(0);
  await expect.poll(() => focused(page)).not.toContain("BODY");
});

test("a double click decides about one suggestion only", async ({ page }) => {
  await open(page);
  await page.getByRole("button", { name: "Detect again" }).click();
  await expect(page.getByText(/^2 links found/)).toBeVisible();
  await page.getByRole("button", { name: /^Dismiss: mobile calls/ }).dblclick({ delay: 60 });
  await page.waitForTimeout(400);
  await expect(page.getByRole("list", { name: "Links that were found" }).getByRole("listitem")).toHaveCount(1);
});

for (const theme of ["dark", "light"] as const) {
  test(`every text of the links can be read (${theme})`, async ({ page }) => {
    await open(page);
    await showTheme(page, theme);
    await page.getByRole("button", { name: /^web-app calls its API/ }).click();
    await page.getByLabel(/^Contract note:/).press("x");
    await page.mouse.move(1, 1);
    await page.waitForTimeout(300);
    expect(await contrast(page)).toEqual([]);
    await page.getByRole("button", { name: "Choose tasks" }).click();
    await expect(page.getByRole("checkbox", { name: /BIL-32/ })).toBeVisible();
    await page.waitForTimeout(300);
    expect(await contrast(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "Add link" }).click();
    await page.waitForTimeout(300);
    expect(await contrast(page)).toEqual([]);
  });
}

test("a commit that breaks a linked project is warned of, and Fix it begins a talk in the other one", async ({ page }) => {
  await goTo(page, "/p/pr0004/code");
  const warning = page.getByRole("region", { name: "Linked projects" });
  await expect(warning).toContainText("mobile uses invoice.voided");
  // It warns, and forbids nothing.
  await page.getByRole("textbox", { name: "Message" }).fill("feat: names");
  await expect(page.getByRole("button", { name: /^Commit 2/ })).toBeEnabled();
  await warning.getByRole("link", { name: "Look at it" }).click();
  await expect(page.getByRole("button", { name: /^mobile gets events from it/ })).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Fix it: invoice.voided" }).click();

  await expect(page.getByText(/Correct it in mobile, at app\/src\/main\/kotlin\/Events\.kt:22/).first()).toBeVisible();
});
