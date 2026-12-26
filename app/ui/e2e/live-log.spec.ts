import { expect, test } from "@playwright/test";
import { open, size } from "./page";

test("a planning run says what it does while it goes on, and its log stays", async ({ page }) => {
  await page.goto("/?mock=wait#/p/pr0004/plan");
  await page.getByRole("textbox", { name: /What do you want to build/ }).fill("Bill in many currencies");
  await size(page);
  const live = page.getByRole("region", { name: "What Claude Code does" });
  await expect(live).toContainText("I look at how invoices are made today");
  await expect(live).toContainText("Reads InvoiceService.java");
  await live.getByRole("button", { name: "Show the whole log" }).click();
  await expect(live.getByRole("log")).toBeVisible();
  // On another screen it goes on, and it is there when the user comes back.
  await page.goto("/?mock=wait#/w/ws0001");
  await page.goto("/?mock=wait#/p/pr0004/plan");
  await expect(page.getByRole("region", { name: "What Claude Code does" })).toContainText("Totals are kept in cents");
});

test("the log of a plan can be read after it", async ({ page }) => {
  await open(page, "/p/pr0004/plan");
  await page.getByRole("textbox", { name: /What do you want to build/ }).fill("Bill in many currencies");
  await size(page);
  const done = page.getByRole("button", { name: "What Claude Code did" });
  await done.click();
  await expect(page.getByRole("log")).toContainText("I look at how invoices are made today");
});
