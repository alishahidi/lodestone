import { expect, test, type Page } from "@playwright/test";
import { barriers, cut, open } from "./page";

const EXAMPLE = "merge develop into this branch, tell me what this changed and is it safe, and also test it";

async function ask(page: Page, request: string) {
  await page.getByRole("textbox", { name: /What do you want to build/ }).fill(request);
  await page.getByRole("button", { name: "Continue" }).click();
}

/** Starts it. A project runs nothing before the user trusts it, and that is asked once. */
async function start(page: Page) {
  await page.getByRole("button", { name: "Start", exact: true }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Trust and run" }).click();
}

const step = (page: Page, name: string) => page.getByRole("listitem").filter({ has: page.getByRole("heading", { name, exact: true }) });

test("one request merges, says what changed, looks for trouble and tests, with one click", async ({ page }) => {
  await open(page, "/p/pr0004");
  await ask(page, EXAMPLE);
  const card = page.getByRole("region", { name: "What Claude Code understood" });
  await expect(card.getByRole("listitem")).toHaveCount(3);
  await expect(card).toContainText("Your branch gets it last");
  await start(page);

  await expect(page).toHaveURL(/\/p\/pr0004\/request\//);
  // It stands still where the user has to look, and nothing was merged until then.
  const result = page.getByRole("region", { name: "The result" });
  await expect(result).toContainText("Look at this first");
  await expect(result).toContainText("look at the migration");
  await expect(step(page, "What changes")).toContainText("V12__currency.sql");
  await expect(step(page, "What can go wrong")).toContainText("The real bank was not asked.");
  await expect(step(page, "Test it")).toContainText("passed");
  await expect(step(page, "Merge it")).toContainText("needs human");
  expect(await cut(page)).toEqual([]);
  expect(await barriers(page)).toEqual([]);

  await page.getByRole("textbox", { name: "Your question" }).fill("What does the migration do?");
  await page.getByRole("button", { name: "Ask", exact: true }).click();
  await expect(page.getByText("It adds a table with one rate")).toBeVisible();

  await page.getByRole("button", { name: /^Merge into/ }).click();
  await expect(result).toContainText("Merged");
  await expect(page.getByText("5 of 5 steps over")).toBeVisible();
  await page.getByRole("link", { name: "All requests" }).click();
  await expect(page.getByRole("region", { name: "Done" })).toContainText("merge develop into this branch");
});

test("a merge that breaks the tests is asked about twice, and can be left", async ({ page }) => {
  await open(page, "/p/pr0004");
  await ask(page, "merge develop into this branch and test it, it breaks");
  await start(page);
  const result = page.getByRole("region", { name: "The result" });
  await expect(result).toContainText("Not ready");
  await expect(step(page, "Test it")).toContainText("On feat/");
  await page.getByRole("button", { name: "Merge anyway" }).click();
  await expect(page.getByRole("button", { name: "Merge it anyway, now" })).toBeVisible();
  await page.getByRole("button", { name: "Do not merge" }).click();
  await expect(result).toContainText("Not merged");
});

test("a request can be stopped, found again, and go on", async ({ page }) => {
  await page.goto("/?mock=wait#/p/pr0004");
  await ask(page, EXAMPLE);
  await start(page);
  await expect(step(page, "Prepare the merge")).toContainText("in progress");
  await page.getByRole("tab", { name: "Overview" }).click();
  await page.getByRole("region", { name: "Requests" }).getByRole("link", { name: /merge develop/ }).click();
  await page.getByRole("button", { name: "Stop", exact: true }).click();
  await expect(page.getByRole("button", { name: "Go on" })).toBeVisible();
});

test("an empty list shows examples that go into the box", async ({ page }) => {
  await open(page, "/p/pr0004/requests");
  await page.getByRole("link", { name: /^Merge develop into this branch/ }).click();
  await expect(page.getByRole("textbox", { name: /What do you want to build/ })).toHaveValue(/^Merge develop into this branch/);
});

test("a request begins on Home, and waits there when it needs you", async ({ page }) => {
  await open(page, "/w/ws0001");
  await page.getByRole("textbox", { name: "What do you want to do?" }).fill("merge develop into this branch, breaks, and test it");
  await page.getByRole("combobox", { name: "Project" }).click();
  await page.getByRole("option", { name: "billing-api" }).click();
  await page.getByRole("button", { name: "Go on" }).click();
  await expect(page.getByRole("textbox", { name: /What do you want to build/ })).toHaveValue(/merge develop/);
  await page.getByRole("button", { name: "Continue" }).click();
  await page.getByRole("button", { name: "Start", exact: true }).click();
  await page.getByRole("button", { name: "Trust and run" }).click();
  await expect(page.getByText("Not ready")).toBeVisible();
  await page.getByRole("link", { name: "Home" }).first().click();
  await page.getByRole("link", { name: /^Open the request: merge develop/ }).click();
  await expect(page.getByText("Not ready")).toBeVisible();
});
