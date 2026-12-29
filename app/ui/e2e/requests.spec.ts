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
  await expect(card.getByRole("list", { name: "What it asks for" }).getByRole("listitem")).toHaveCount(3);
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
  await expect(page.getByText("6 of 6 steps over")).toBeVisible();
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
  await page.getByRole("button", { name: "Continue" }).click();
  await start(page);
  await expect(page.getByText("Not ready")).toBeVisible();
  await page.getByRole("link", { name: "Home" }).first().click();
  // The words were used, so the box is free for the next ones.
  await expect(page.getByRole("textbox", { name: "What do you want to do?" })).toHaveValue("");
  await page.getByRole("link", { name: /^Open the request: merge develop/ }).click();
  await expect(page.getByText("Not ready")).toBeVisible();
});

test("one message finds the linked project, compares it, merges, tests and writes a document", async ({ page }) => {
  await open(page, "/p/pr0004");
  await page.getByRole("textbox", { name: /What do you want to build/ }).fill("merge develop into this branch, tell me what changed and if it is safe, test it, and create a document");
  await expect(page.getByRole("list", { name: "Found for this" })).toContainText("Document");
  expect(await cut(page)).toEqual([]);
  expect(await barriers(page)).toEqual([]);
  await page.getByRole("button", { name: "Continue" }).click();
  const card = page.getByRole("region", { name: "What Claude Code understood" });
  await expect(card.getByRole("list", { name: "Also used" })).toContainText("Document: What comes with this");
  await expect(card.getByRole("list", { name: "Done when" })).toBeVisible();
  await start(page);
  await expect(step(page, "Does it fit the linked projects")).toContainText("RATE_API_URL is not set in");
  await expect(page.getByRole("region", { name: "The result" })).toContainText("RATE_API_URL");
  expect(await cut(page)).toEqual([]);
  expect(await barriers(page)).toEqual([]);
  await page.getByRole("button", { name: /^Merge into/ }).click();
  await page.getByRole("link", { name: "Open the document" }).click();
  await expect(page).toHaveURL(/\/docs\?doc=/);
  await expect(page.getByRole("heading", { name: "What comes with this" }).first()).toBeVisible();
});

test("a talk answers, is found again, and becomes a request", async ({ page }) => {
  await open(page, "/p/pr0004");
  await page.getByRole("combobox", { name: "How it works" }).click();
  await page.getByRole("option", { name: "Just talk" }).click();
  await page.getByRole("textbox", { name: /What do you want to build/ }).fill("Is a table for the rates a good idea?");
  await page.getByRole("button", { name: "Talk", exact: true }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Trust and run" }).click();
  await expect(page.getByText("It adds a table with one rate")).toBeVisible();
  await expect(page.getByText("Nothing is changed")).toBeVisible();
  expect(await cut(page)).toEqual([]);
  expect(await barriers(page)).toEqual([]);

  await page.getByRole("navigation").getByRole("link", { name: "Requests" }).first().click();
  await page.getByRole("region", { name: "Talks" }).getByRole("link", { name: /Is a table/ }).click();
  await page.getByRole("button", { name: "Do this" }).click();
  await expect(page.getByRole("textbox", { name: /What do you want to build/ })).toHaveValue(/^Do what you answered to/);
  await expect(page.getByRole("list", { name: "Found for this" })).toContainText("Is a table for the rates");
  await expect(page.getByRole("combobox", { name: "How it works" })).toContainText("Ask first");
  await expect(page.getByRole("button", { name: "Continue" })).toBeEnabled();
});

test("words that were not sent are found again under Requests", async ({ page }) => {
  await open(page, "/w/ws0001");
  await page.getByRole("textbox", { name: "What do you want to do?" }).fill("Half of an idea");
  await page.getByRole("navigation").getByRole("link", { name: "Requests" }).first().click();
  await page.getByRole("region", { name: "Drafts" }).getByRole("link", { name: /Half of an idea/ }).click();
  await expect(page.getByRole("textbox", { name: "What do you want to do?" })).toHaveValue("Half of an idea");
});

test("a merge goes into the new branch that was chosen, and the page begins at its top", async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 600 });
  await open(page, "/p/pr0004");
  await page.getByRole("textbox", { name: /What do you want to build/ }).fill("merge develop into this branch and test it");
  await page.getByRole("combobox", { name: "Work on" }).click();
  await page.getByRole("option", { name: "A new branch" }).click();
  const name = await page.getByRole("textbox", { name: "Name of the branch" }).inputValue();
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByLabel("The merge")).toContainText(name);
  // The branch is kept with the words when the window is closed.
  await page.reload();
  await expect(page.getByRole("textbox", { name: "Name of the branch" })).toHaveValue(name);
  await expect(page.getByLabel("The merge")).toContainText(name);
  await start(page);
  await expect(page.getByText(`develop into ${name}`)).toBeVisible();
  expect(await page.locator("#main").evaluate((view) => view.scrollTop)).toBe(0);
});
