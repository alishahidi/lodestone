import { expect, test } from "@playwright/test";
import { contrast, cut, focused, open, showTheme } from "./page";

// The Inbox in a real browser: focus, long names and small windows.

const long = "NameWithoutAnySpaces".repeat(5);

test("the inbox fits in every window, also with long names", async ({ page }) => {
  await open(page, "/w/ws0001/inbox");
  const found: string[] = [];
  const sizes = [{ width: 1280, height: 820 }, { width: 960, height: 600 }, { width: 640, height: 410 }];
  const look = async (what: string) => {
    for (const size of sizes) {
      await page.setViewportSize(size);
      await page.waitForTimeout(150);
      found.push(...(await cut(page)).map((c) => `${size.width} ${what}: ${c}`));
    }
  };
  await expect(page.getByText("architecture-chat.txt")).toBeVisible();
  await page.getByLabel("Or paste text").fill(`${long}\nsk-ant-0123456789abcdefghij`);
  await look("drop");
  await page.getByRole("button", { name: "Read and propose" }).click();
  await expect(page.getByRole("heading", { name: "Money without floats" })).toBeVisible();
  await page.getByRole("button", { name: "Edit" }).click();
  await page.getByLabel("Title").fill(long);
  await page.getByLabel("New words in their place").fill("x".repeat(400));
  await look("edit");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("heading", { name: long })).toBeVisible();
  await look("review");
  await page.getByRole("button", { name: "Accept", exact: true }).click();
  await page.getByRole("button", { name: "Apply 1 accepted" }).click();
  await expect(page.getByRole("region", { name: /^Files in/ })).toBeVisible();
  await look("apply");
  expect(found).toEqual([]);
});

test("the inbox works by keyboard alone, and the focus is never lost", async ({ page }) => {
  await open(page, "/w/ws0001/inbox");
  const lost: string[] = [];
  // On a busy computer the next part comes a moment later. Then the keyboard must be there.
  const look = async (after: string) => {
    const isThere = async () => !(await focused(page)).startsWith("BODY");
    await expect.poll(isThere, { timeout: 3000 }).toBe(true).catch(() => lost.push(after));
  };
  const press = async (name: string | RegExp, exact = false) => {
    await page.getByRole("button", { name, exact }).press("Enter");
    await page.waitForTimeout(400);
    await look(String(name));
  };
  await press("Add files");
  await press("Leave out thursday.md");
  await page.getByLabel("Or paste text").fill("Notes");
  await press("Read and propose");
  await expect(page.getByRole("heading", { name: "Money without floats" })).toBeVisible();
  await page.waitForTimeout(200);
  await look("the end of the reading");
  await press("Accept", true);
  await expect(page.getByRole("heading", { name: "Old migrations stay" })).toBeFocused();
  await press("Edit");
  await press("Cancel");
  await press("Reject");
  await press("Accept all");
  await press("Apply 3 accepted");
  await expect(page.getByRole("checkbox", { name: "Write into docs-site" })).toBeChecked();
  await press("Write these files");
  await expect(page.getByRole("heading", { name: "3 proposals taken over" })).toBeFocused();
  await press("Undo");
  await page.getByRole("link", { name: "Review the other 1" }).press("Enter");
  await expect(page.getByRole("heading", { name: "Test after each run" })).toBeVisible();
  await look("review the other one");
  await press("Delete");
  await press("Delete it now");
  await expect(page.getByLabel("Or paste text")).toBeVisible();
  await look("delete");
  expect(lost).toEqual([]);
});

test("the library is brought in line by keyboard, and it fits in every window", async ({ page }) => {
  await open(page, "/w/ws0001/library");
  await page.getByRole("button", { name: "Align everything" }).press("Enter");
  const title = page.getByRole("heading", { name: "3 proposals for your library" });
  await expect(title).toBeVisible();
  await page.waitForTimeout(200);
  expect(await focused(page)).not.toMatch(/^BODY/);
  const found: string[] = [];
  for (const [what, route] of [["review", ""], ["library", "/w/ws0001/library"], ["inbox", "/w/ws0001/inbox"]] as const) {
    if (route) await page.evaluate((to) => (window.location.hash = to), route);
    for (const size of [{ width: 1280, height: 820 }, { width: 960, height: 600 }, { width: 640, height: 410 }]) {
      await page.setViewportSize(size);
      await page.waitForTimeout(150);
      found.push(...(await cut(page)).map((c) => `${size.width} ${what}: ${c}`));
    }
  }
  expect(found).toEqual([]);
  // What waits is opened again, and not read twice.
  await page.getByRole("button", { name: "Align everything" }).press("Enter");
  await expect(title).toBeVisible();
});

test("a message between projects fits, is readable, and works by keyboard alone", async ({ page }) => {
  await open(page, "/w/ws0001/inbox");
  const row = page.getByRole("button", { name: /^Message from shared-lib, waits for a task/ });
  const message = page.getByRole("region", { name: "Message from shared-lib to billing-api" });
  for (const size of [{ width: 1280, height: 820 }, { width: 640, height: 410 }]) {
    await page.setViewportSize(size);
    const back = page.getByRole("button", { name: "Inbox", exact: true });
    // In a small window the message covers the list.
    if (size.width < 1000) await back.press("Enter");
    await row.press("Enter");
    await expect(message.getByRole("button", { name: "Send to BIL-32 now" })).toBeVisible();
    await expect.poll(() => focused(page)).not.toContain("BODY");
    await message.getByRole("button", { name: "Dismiss" }).scrollIntoViewIfNeeded();
    await expect(message.getByRole("button", { name: "Dismiss" })).toBeInViewport();
    expect(await cut(page)).toEqual([]);
    for (const theme of ["dark", "light"] as const) {
      await showTheme(page, theme);
      // The colours need a moment to change.
      await page.waitForTimeout(300);
      expect(await contrast(page)).toEqual([]);
    }
  }
  await message.getByRole("button", { name: "Dismiss" }).press("Enter");
  await expect(message).toHaveCount(0);
  await expect(row).toHaveCount(0);
  await expect.poll(() => focused(page)).not.toContain("BODY");
});
