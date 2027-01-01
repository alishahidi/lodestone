import { expect, test, type Page } from "@playwright/test";
import { barriers, cut, open } from "./page";

const EXAMPLE = "merge develop into this branch, tell me what this changed and is it safe, and also test it";
const BOX = /What do you want to/;

const box = (page: Page) => page.getByRole("textbox", { name: BOX });
const say = async (page: Page, words: string) => {
  await box(page).fill(words);
  await page.getByRole("button", { name: "Do it", exact: true }).click();
};
/** A project runs nothing before the user trusts it, and that is asked once. */
const trust = (page: Page) => page.getByRole("dialog").getByRole("button", { name: "Trust and run" }).click();
const start = async (page: Page) => {
  await page.getByRole("button", { name: "Start", exact: true }).click();
  await trust(page);
};
const point = (page: Page, name: string) => page.getByRole("listitem", { name, exact: true });
const asked = (page: Page) => page.getByRole("region", { name: "This needs you" });

test("one message merges in a safe copy, says what changed, tests, and waits for the click", async ({ page }) => {
  await open(page, "/p/pr0004");
  await say(page, EXAMPLE);
  // A merge always shows its line first.
  const card = page.getByRole("region", { name: "What Claude Code understood" });
  await expect(card.getByRole("list", { name: "What it asks for" }).getByRole("listitem")).toHaveCount(3);
  await expect(card.getByLabel("The merge")).toContainText("feat/login");
  await start(page);

  await expect(page).toHaveURL(/\/p\/pr0004\/request\//);
  await expect(asked(page)).toContainText("Look at this first");
  await expect(asked(page)).toContainText("look at the migration");
  await expect(page.getByText("In a safe copy. feat/login does not change.")).toBeVisible();
  await expect(point(page, "What can go wrong")).toContainText("The real bank was not asked.");
  await expect(point(page, "Test it")).toContainText("passed");
  await expect(page.getByRole("region", { name: "develop → feat/login" })).toContainText("waits for you");
  expect(await cut(page)).toEqual([]);
  expect(await barriers(page)).toEqual([]);

  await page.getByRole("button", { name: /^Merge into/ }).click();
  await expect(page.getByText("feat/login has it now")).toBeVisible();
  await expect(point(page, "What is next").getByRole("button").first()).toBeVisible();
  // It is found again, with one click, from every screen.
  await page.getByRole("link", { name: "All my work" }).click();
  await expect(page.getByRole("region", { name: "Done" })).toContainText("merge develop into this branch");
});

test("a merge that breaks the tests is asked about twice, can be tested again, and can be left", async ({ page }) => {
  await open(page, "/p/pr0004");
  await say(page, "merge develop into this branch and test it, it breaks");
  await start(page);
  await expect(asked(page)).toContainText("Not ready");
  await expect(point(page, "Test it")).toContainText("On feat/");
  // It asks nothing while the tests run once more.
  await Promise.all([asked(page).waitFor({ state: "detached" }), page.getByRole("button", { name: "Test again" }).click()]);
  await expect(asked(page)).toContainText("Not ready");
  await page.getByRole("button", { name: "Merge anyway" }).click();
  await expect(page.getByRole("button", { name: "Merge it anyway, now" })).toBeVisible();
  await page.getByRole("button", { name: "Do not merge" }).click();
  await expect(page.getByText("Not merged. Your branch is as it was.")).toBeVisible();
});

test("a conflict is decided beside the talk, and then the merge goes on", async ({ page }) => {
  await open(page, "/p/pr0004");
  await say(page, "merge develop into this branch and test it, with a conflict");
  await start(page);
  await page.getByRole("button", { name: "Decide which lines stay" }).click();
  const stage = page.getByRole("region", { name: "Decide which lines stay" });
  const go = stage.getByRole("button", { name: "Go on with these lines" });
  await expect(go).toBeDisabled();
  // Nothing is merged from here: the tests come first.
  await expect(stage.getByRole("button", { name: "Finish the merge" })).toHaveCount(0);
  const places = stage.getByRole("region", { name: /^Place \d+ of/ });
  await expect(places).toHaveCount(2);
  for (const place of await places.all()) {
    // It is marked once it is kept.
    await place.getByRole("radio").first().click();
    await expect(place.getByRole("radio").first()).toBeChecked();
  }
  await go.click();
  await expect(point(page, "Test it")).toContainText("passed");
});

test("what cannot be looked at now can be left out, and the merge still waits", async ({ page }) => {
  await open(page, "/p/pr0004");
  await say(page, `${EXAMPLE}, but the limit is reached`);
  await start(page);
  await page.getByRole("button", { name: "Go on without the look" }).click();
  await expect(asked(page)).toContainText("Nobody looked for what can go wrong.");
  await expect(page.getByRole("button", { name: /^Merge into/ })).toBeVisible();
});

test("a clear change begins at once, is seen beside the talk, and can be taken out again", async ({ page }) => {
  await open(page, "/p/pr0004");
  await say(page, "Fix the rounding of the totals");
  await trust(page);
  await expect(page).toHaveURL(/\/request\//);
  await expect(page.getByText("In a safe copy. Your folder does not change.")).toBeVisible();
  await expect(page.getByText("It is in your folder, not committed")).toBeVisible({ timeout: 15_000 });
  await expect(page.getByRole("region", { name: "What it changed" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Take it out again" })).toBeVisible();
  expect(await barriers(page)).toEqual([]);
});

test("a change after an answer waits for a yes, also after a look at another page, and can be left out", async ({ page }) => {
  await open(page, "/p/pr0004");
  const words = "Explain the rounding of the totals, then fix it";
  const asks = () => expect(asked(page)).toContainText("The answer is above. Shall this change still be made?", { timeout: 15_000 });
  await say(page, words);
  await trust(page);
  await asks();
  await expect(page.getByText("In a safe copy. Your folder does not change.")).toHaveCount(0);
  expect(await cut(page)).toEqual([]);
  expect(await barriers(page)).toEqual([]);
  const talk = page.url();
  await page.getByRole("link", { name: "All my work" }).click();
  await page.goto(talk);
  await page.getByRole("button", { name: "Make the change" }).click();
  await expect(page.getByText("It is in your folder, not committed")).toBeVisible({ timeout: 15_000 });

  await open(page, "/p/pr0004");
  await say(page, words);
  await asks();
  await page.getByRole("button", { name: "Leave it out" }).click();
  await expect(point(page, "What is next")).toBeVisible();
  await expect(page.getByText("It is in your folder, not committed")).toHaveCount(0);
});

test("a talk answers, goes on, and takes another way that leaves the first one as it is", async ({ page }) => {
  await open(page, "/p/pr0004");
  await page.getByRole("combobox", { name: "How it works" }).click();
  await page.getByRole("option", { name: "Just talk" }).click();
  await box(page).fill("Is a table for the rates a good idea?");
  await page.getByRole("button", { name: "Talk", exact: true }).click();
  await trust(page);
  await expect(page.getByText("It adds a table with one rate")).toBeVisible();
  const first = page.url();

  await box(page).fill("And without a table?");
  await page.getByRole("button", { name: "Talk", exact: true }).click();
  await expect(page.locator(".said")).toHaveText(["Is a table for the rates a good idea?", "And without a table?"]);
  await expect(page.getByText("It adds a table with one rate")).toHaveCount(2);
  expect(page.url().split("?")[0]).toBe(first.split("?")[0]);

  await page.locator(".pt", { hasText: "And without a table?" }).hover();
  await page.getByRole("button", { name: "Another way from here" }).last().click();
  await expect(box(page)).toHaveValue("And without a table?");
  await expect(page.getByText("This talk stays as it is.")).toBeVisible();
  await box(page).fill("And with a file?");
  await page.getByRole("button", { name: "Talk", exact: true }).click();
  await expect(page.locator(".said")).toHaveText(["Is a table for the rates a good idea?", "And with a file?"]);
  // What follows stays in this way.
  await box(page).fill("Which file?");
  await page.getByRole("button", { name: "Talk", exact: true }).click();
  await expect(page.locator(".said").last()).toHaveText("Which file?");
  // The way before is still there, also when this one is in the bin.
  await page.getByRole("button", { name: "Put this talk into the bin" }).click();
  await expect(page).toHaveURL(/\/requests$/);
  await page.goto(first);
  await expect(page.locator(".said")).toHaveText(["Is a table for the rates a good idea?", "And without a table?"]);
});

test("words from the box below a page keep to what the user chose, and are read once", async ({ page }) => {
  await open(page, "/w/ws0001");
  await page.getByRole("combobox", { name: "How it works" }).click();
  await page.getByRole("option", { name: "Ask first" }).click();
  await page.getByRole("link", { name: /^Links/ }).click();
  await page.getByRole("textbox", { name: /^Ask, or say/ }).fill("Fix the total of an invoice");
  await page.getByRole("textbox", { name: /^Ask, or say/ }).press("Control+Enter");
  await expect(page.getByRole("region", { name: "What Claude Code understood" })).toBeVisible();
  await expect(page).toHaveURL(/#\/w\/ws0001/);
  // Another project is chosen: nothing is read again without a click.
  await page.getByRole("region", { name: "What do you want to do?" }).getByRole("combobox", { name: "Project" }).click();
  const now = page.getByRole("option", { selected: false });
  await now.first().click();
  await expect(page.getByRole("button", { name: "Continue", exact: true })).toBeEnabled();
  await expect(page.getByRole("region", { name: "What Claude Code understood" })).toHaveCount(0);
});

test("words that are written while it works wait, survive a reload, and come next", async ({ page }) => {
  await page.goto("/?mock=wait#/p/pr0004");
  await say(page, EXAMPLE);
  await start(page);
  const writes = page.getByRole("textbox", { name: "Write while it works" });
  await writes.fill("Then write a document about it");
  await page.getByRole("button", { name: "Do it after this" }).click();
  await expect(page.getByRole("list", { name: "Comes next" })).toContainText("Then write a document about it");
  await writes.fill("Half of an idea");
  await page.getByRole("button", { name: "Stop", exact: true }).click();
  await expect(page.getByRole("button", { name: "Go on", exact: true })).toBeVisible();
  // What was typed and not sent stands in the box, whatever became of the work.
  await expect(box(page)).toHaveValue("Half of an idea");
  await expect(page.getByRole("list", { name: "Comes next" })).toContainText("Then write a document about it");
});

test("one message finds the linked project, compares it, merges, tests and writes a document", async ({ page }) => {
  await open(page, "/p/pr0004");
  await box(page).fill("merge develop into this branch, tell me what changed and if it is safe, test it, and create a document");
  await expect(page.getByRole("list", { name: "Found for this" })).toContainText("Document");
  expect(await cut(page)).toEqual([]);
  expect(await barriers(page)).toEqual([]);
  await page.getByRole("button", { name: "Do it", exact: true }).click();
  const card = page.getByRole("region", { name: "What Claude Code understood" });
  await expect(card.getByRole("list", { name: "Also used" })).toContainText("Document: What comes with this");
  await expect(card.getByRole("list", { name: "Done when" })).toBeVisible();
  await start(page);
  await expect(point(page, "Does it fit the linked projects")).toContainText("RATE_API_URL is not set in");
  await expect(asked(page)).toContainText("RATE_API_URL");
  await page.getByRole("button", { name: /^Merge into/ }).click();
  const paper = page.getByRole("region", { name: "What comes with this" });
  await expect(paper.getByRole("heading", { name: "What comes with this" }).first()).toBeVisible();
  await paper.getByRole("link", { name: "Open Documents" }).click();
  await expect(page).toHaveURL(/\/docs\?doc=/);
});

test("a message begins on the first page, and waits there when it needs the user", async ({ page }) => {
  await open(page, "/w/ws0001");
  await page.getByRole("region", { name: "What do you want to do?" }).getByRole("combobox", { name: "Project" }).click();
  await page.getByRole("option", { name: "billing-api" }).click();
  await say(page, "merge develop into this branch, breaks, and test it");
  await start(page);
  await expect(asked(page)).toContainText("Not ready");
  await page.getByRole("link", { name: /^New/ }).click();
  // The words were used, so the box is free for the next ones.
  await expect(box(page)).toHaveValue("");
  await page.getByRole("link", { name: /^Open the request: merge develop/ }).click();
  await expect(asked(page)).toContainText("Not ready");
});

test("what waits can be put aside, and comes back when it is asked for", async ({ page }) => {
  await open(page, "/w/ws0001");
  const rows = page.getByRole("list", { name: "Needs you" }).locator(".pt");
  await expect(rows.first()).toBeVisible();
  await expect(page.getByRole("button", { name: "Bring them in" })).toBeVisible();
  const count = await rows.count();
  await rows.first().getByRole("button", { name: "Later" }).click();
  await expect(rows).toHaveCount(count - 1);
  await page.reload();
  await expect(rows).toHaveCount(count - 1);
  await page.getByRole("button", { name: "1 put aside. Show it" }).click();
  await expect(rows).toHaveCount(count);
  expect(await cut(page)).toEqual([]);
  expect(await barriers(page)).toEqual([]);
});

test("words that were not sent are found again in All my work, wherever they were typed", async ({ page }) => {
  await open(page, "/w/ws0001");
  await box(page).fill("Half of an idea");
  await page.getByRole("link", { name: "Branches", exact: true }).click();
  await page.getByRole("textbox", { name: /^Ask, or say/ }).fill("Another half");
  await page.getByRole("link", { name: "All my work" }).click();
  await page.reload();
  // The box on a place keeps its words too.
  await expect(page.getByRole("textbox", { name: /^Ask, or say/ })).toHaveValue("Another half");
  await page.getByRole("list", { name: "All" }).getByRole("link", { name: /Half of an idea/ }).click();
  await expect(box(page)).toHaveValue("Half of an idea");
});

test("a merge goes into the new branch that was chosen, also after a restart", async ({ page }) => {
  await open(page, "/p/pr0004", { width: 960, height: 600 });
  await box(page).fill("merge develop into this branch and test it");
  await page.getByRole("combobox", { name: "Work on" }).click();
  await page.getByRole("option", { name: "A new branch" }).click();
  // The name comes from what was written, and that is thought of a moment later.
  await expect(page.getByRole("textbox", { name: "Name of the branch" })).toHaveValue(/merge-develop/);
  const name = await page.getByRole("textbox", { name: "Name of the branch" }).inputValue();
  await page.getByRole("button", { name: "Do it", exact: true }).click();
  await expect(page.getByLabel("The merge")).toContainText(name);
  await page.reload();
  await expect(page.getByRole("textbox", { name: "Name of the branch" })).toHaveValue(name);
  await expect(page.getByLabel("The merge")).toContainText(name);
  await start(page);
  await expect(page.getByText(`In a safe copy. ${name} does not change.`)).toBeVisible();
  // In a narrow window nothing covers the talk by itself.
  await expect(page.locator(".stage")).toHaveCount(0);
  await page.getByRole("button", { name: "Show what it is about" }).click();
  await expect(page.locator(".stage")).toBeVisible();
  expect(await cut(page)).toEqual([]);
});
