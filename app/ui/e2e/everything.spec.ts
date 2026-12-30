import { expect, test, type Page } from "@playwright/test";
import { open } from "./page";

type Click = [role: "link" | "button" | "tab" | "radio", name: string | RegExp];
const side = (name: string | RegExp): Click => ["link", name];

/** Every feature, with the clicks that lead to it from any page, and something that is only there. A new one belongs here. */
const features: [name: string, clicks: Click[], seen: (page: Page) => ReturnType<Page["locator"]>][] = [
  ["write a message", [side(/^New/)], (p) => p.getByRole("textbox", { name: "What do you want to do?" })],
  ["what waits for the user", [side(/^New/)], (p) => p.getByRole("list", { name: "Needs you" })],
  ["every talk and draft", [side("All my work")], (p) => p.getByRole("heading", { name: "All my work" })],
  ["search", [["button", "Find anything"]], (p) => p.getByRole("combobox", { name: "Search or run" })],
  ["commit", [side(/^Code/)], (p) => p.getByRole("button", { name: /^Commit \d/ })],
  ["branches", [side("Branches")], (p) => p.getByRole("button", { name: "New branch", exact: true })],
  ["the code of every file", [side(/^Code/), ["button", "All"]], (p) => p.getByRole("button", { name: /^README.md/ })],
  ["ask or note at a line of code", [side(/^Code/), ["button", /^Line 11:/]], (p) => p.getByRole("button", { name: "Keep as a note" })],
  ["a review of the change", [side(/^Code/)], (p) => p.getByRole("button", { name: "Let Claude Code review it" })],
  ["take one part of a change out", [side(/^Code/)], (p) => p.getByRole("button", { name: "Take this part out" }).first()],
  ["where the branch goes", [side(/^Code/)], (p) => p.getByRole("combobox", { name: /^Target of/ })],
  ["merge any two branches", [side("Branches"), ["button", "Merge branches"]], (p) => p.getByRole("dialog", { name: "Merge branches" })],
  ["the board of a project", [side(/^Board/)], (p) => p.locator("a.task").first()],
  ["the order of the tasks", [side(/^Board/), ["button", "Order"]], (p) => p.getByRole("region", { name: "Task dependencies" })],
  ["the plan", [side("Project"), ["tab", "Plan"]], (p) => p.getByRole("tab", { name: "Plan", selected: true })],
  ["documents", [side("Documents")], (p) => p.getByRole("button", { name: "New documents" })],
  ["rules for documents", [side("Documents"), ["button", "Rules for documents"]], (p) => p.getByRole("article").getByRole("button", { name: "Save as Markdown" })],
  ["what a project used", [side("Project"), ["tab", "Usage"]], (p) => p.getByRole("region", { name: /^Limits/ })],
  ["settings of a project", [side("Project"), ["tab", "Settings"]], (p) => p.getByRole("button", { name: "Edit project" })],
  ["live", [side(/^Live/)], (p) => p.getByRole("article", { name: /live$/ }).first()],
  ["inbox", [side(/^Inbox/)], (p) => p.getByLabel("Or paste text")],
  ["links", [side(/^Links/)], (p) => p.getByRole("button", { name: /link/i }).first()],
  ["every use of another project", [side(/^Links/), ["button", "Every use"]], (p) => p.getByRole("list", { name: "Every use" })],
  ["what would break", [side(/^Links/)], (p) => p.getByRole("button", { name: "What would break?" })],
  ["library", [side("Library")], (p) => p.getByRole("heading", { name: "Library", level: 1 })],
  ["what Claude reads", [side("Library"), ["tab", "What Claude reads"]], (p) => p.getByLabel("File path")],
  ["who wins", [side("Library"), ["tab", "Who wins"]], (p) => p.getByRole("list", { name: /^Sources/ })],
  ["what each project gets", [side("Library"), ["tab", "Who gets what"]], (p) => p.getByRole("table", { name: "What each project gets" })],
  ["the files of the library in projects", [side("Library"), ["tab", "Files in projects"]], (p) => p.getByRole("button", { name: "What differs" })],
  ["packs", [side("Library"), ["tab", "Packs"]], (p) => p.getByRole("tab", { name: "Packs", selected: true })],
  ["projects", [side(/^Projects/)], (p) => p.getByLabel("Filter projects")],
  ["add a project", [side(/^Projects/), ["button", "Add project"]], (p) => p.getByRole("dialog", { name: "Add a project" })],
  ["the tasks as a list", [side(/^Board/), ["button", "List"]], (p) => p.getByRole("list", { name: "Tasks" })],
  ["the time that each milestone took", [side(/^Board/), ["button", "Time"]], (p) => p.getByRole("region", { name: "Timeline" })],
  ["the board of all projects", [side("All boards")], (p) => p.getByLabel("Filter tasks")],
  ["a workspace task", [side("Overview"), ["link", "New workspace task"]], (p) => p.getByRole("button", { name: "Plan the workspace task" })],
  ["budget", [side("Budget")], (p) => p.getByLabel("Warn at")],
  ["reports", [side("Reports")], (p) => p.getByRole("button", { name: "Previous week" })],
  ["other workspaces", [["button", /^Workspace: /]], (p) => p.getByRole("menuitem", { name: /workspace/i }).first()],
  ["settings", [side("Settings")], (p) => p.getByLabel("Path to claude")],
  ["setup", [side("Setup")], (p) => p.locator("#main").getByRole("button", { name: "Continue" })],
  ["notifications", [["button", /^Notifications/]], (p) => p.getByRole("button", { name: "Mark all read" })],
  ["pause everything", [], (p) => p.getByRole("button", { name: "Pause all" })],
  ["light or dark", [], (p) => p.getByRole("button", { name: "Light or dark" })],
];

test("every feature is reached with at most two clicks, from any page", async ({ page }) => {
  test.setTimeout(90_000);
  await open(page, "/debug");
  await expect(page.getByRole("navigation", { name: "Main" }).getByRole("combobox", { name: "Project" })).toBeVisible();
  for (const [name, clicks, seen] of features) {
    await test.step(name, async () => {
      expect(clicks.length).toBeLessThanOrEqual(2);
      for (const [i, [role, called]] of clicks.entries()) {
        const from = i === 0 && role === "link" ? page.getByRole("navigation", { name: "Main" }) : page;
        await from.getByRole(role, { name: called, exact: typeof called === "string" }).first().click({ timeout: 5000 });
      }
      await expect(seen(page), name).toBeVisible();
      await page.keyboard.press("Escape");
      await page.evaluate(() => (window.location.hash = "/debug"));
    });
  }
});

/** Every field that takes more than a word, and is not sent by itself. */
const fields: [name: string, route: string, prepare: Click[], field: (page: Page) => ReturnType<Page["locator"]>][] = [
  ["the box on the first page", "/w/ws0001", [], (p) => p.getByRole("textbox", { name: "What do you want to do?" })],
  ["the box of a project", "/p/pr0004", [], (p) => p.getByRole("textbox", { name: /What do you want to build/ })],
  ["the box on a place", "/p/pr0004/branches", [], (p) => p.getByRole("textbox", { name: /^Ask, or say/ })],
  ["what should change at a line", "/p/pr0004/code", [["button", /^Line 11:/]], (p) => p.getByRole("textbox", { name: "What should change here?" })],
  ["the message of a commit", "/p/pr0004/code", [], (p) => p.getByRole("textbox", { name: "Message" })],
  ["a message to a task that runs", "/w/ws0001/live", [], (p) => p.getByRole("textbox", { name: "Message to BIL-32" })],
  ["a workspace task", "/w/ws0001/changes/new", [], (p) => p.getByRole("textbox", { name: "What should change across your projects?" })],
  ["names of new documents", "/p/pr0004/docs", [["button", "New documents"]], (p) => p.getByRole("textbox", { name: "Titles" })],
];

test("everything that was typed is there after the window was closed", async ({ page }) => {
  await open(page, "/debug");
  for (const [name, route, prepare, field] of fields) {
    await test.step(name, async () => {
      const show = async () => {
        await page.evaluate((to) => (window.location.hash = to), route);
        for (const [role, called] of prepare) await page.getByRole(role, { name: called }).click();
      };
      await show();
      await field(page).fill(`Half of ${name}`);
      await page.evaluate(() => (window.location.hash = "/debug"));
      await page.reload();
      await show();
      await expect(field(page), name).toHaveValue(`Half of ${name}`);
    });
  }
});
