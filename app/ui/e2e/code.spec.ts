import { expect, test, type Page } from "@playwright/test";
import { contrast, cut, focused, open, showTheme } from "./page";

const code = "/p/pr0004/code";
const wide = { width: 1440, height: 900 };
const lines = (page: Page) => page.getByRole("group", { name: /^Lines of/ });
const trust = (page: Page) => page.getByRole("dialog").getByRole("button", { name: "Trust and run" }).click();
const file = (page: Page, name: string) => page.getByRole("region", { name: "Files", exact: true }).getByRole("button", { name: new RegExp(`^${name}`) });

test("a change is looked at file by file, and one that changed again is not looked at any more", async ({ page }) => {
  await open(page, code, wide);
  await expect(page.getByText("0 of 2 looked at")).toBeVisible();
  await page.getByRole("button", { name: "Looked at, next" }).click();
  // The next one comes by itself.
  await expect(page.getByRole("heading", { name: "test/name.test.ts" })).toBeVisible();
  await expect(page.getByText("1 of 2 looked at")).toBeVisible();
  await file(page, "name.ts").click();
  await page.getByRole("button", { name: /^Line 11:/ }).click();
  await page.getByLabel("What should change here?").fill("refuse an empty name");
  await page.getByRole("button", { name: "Change it now" }).click();
  await expect(page.getByText("Like this?")).toBeVisible();
  // Nothing is written before the user says so.
  await expect(lines(page).getByText("An empty name is no name.")).toHaveCount(1);
  await page.getByRole("button", { name: "Put it in" }).click();
  await expect(page.getByText("It is in your file.")).toBeVisible();
  await expect(page.getByText("0 of 2 looked at")).toBeVisible();
  await page.getByRole("button", { name: "Undo", exact: true }).click();
  await expect(lines(page).getByText("An empty name is no name.")).toHaveCount(0);
  await expect(page.getByText("1 of 2 looked at")).toBeVisible();
});

test("one part is taken out and comes back, and what changed meanwhile is never lost", async ({ page }) => {
  await open(page, code, wide);
  await expect(lines(page).getByText("user.changedAt")).toBeVisible();
  await lines(page).getByText("user.name = name.trim();").hover();
  await page.getByRole("button", { name: "Take this part out" }).first().click();
  await trust(page);
  await expect(page.getByText("This part is taken out.")).toBeVisible();
  await expect(lines(page).getByText("user.changedAt")).toHaveCount(0);
  // The other part is still there.
  await expect(lines(page).getByText(/toLowerCase/)).toBeVisible();
  await page.getByRole("button", { name: "Undo", exact: true }).click();
  await expect(lines(page).getByText("user.changedAt")).toBeVisible();
});

test("a small edit by hand is there after a reload, is saved, and is refused when the file changed on the disk", async ({ page }) => {
  await open(page, code, wide);
  await page.getByRole("button", { name: "Edit", exact: true }).click();
  const text = page.getByRole("textbox", { name: "Text of src/user/name.ts" });
  await text.press("Control+Home");
  await text.pressSequentially("// mine\n");
  await page.reload();
  await expect(page.getByText("You typed something here that is not saved.")).toBeVisible();
  await page.getByRole("button", { name: "Go on with it" }).click();
  await expect(text).toHaveValue(/^\/\/ mine\n/);
  await text.press("Control+s");
  await expect(page.getByText("It is saved.")).toBeVisible();
  await expect(lines(page).getByText("// mine")).toBeVisible();
  // Another program writes the file while the user types.
  await page.getByRole("button", { name: "Edit", exact: true }).click();
  await text.press("Control+Home");
  await text.pressSequentially("// more\n");
  await page.evaluate(async () => {
    const { invoke } = (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, args: object) => Promise<{ text: string; stamp: string }> } }).__TAURI_INTERNALS__;
    const about = { projectId: "pr0004", path: "src/user/name.ts" };
    const { stamp } = await invoke("code_read", about);
    await invoke("code_save", { ...about, stamp, text: "// theirs\n" });
  });
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("alert")).toContainText("Nothing was written");
  await expect(text).toHaveValue(/^\/\/ more\n/);
});

test("Claude Code reviews at the lines, and all notes begin one talk", async ({ page }) => {
  await open(page, code, wide);
  await page.getByRole("button", { name: "Let Claude Code review it" }).click();
  await trust(page);
  const said = page.getByRole("region", { name: "Note of Claude Code" });
  await expect(said).toContainText("serious");
  await said.getByRole("button", { name: "It is fine" }).click();
  await expect(said).toHaveCount(0);
  for (const [line, words] of [[2, "say letters"], [11, "refuse an empty name"]] as const) {
    if (line === 2) await page.getByRole("button", { name: /^7 lines without a change/ }).click();
    await page.getByRole("button", { name: new RegExp(`^Line ${line}:`) }).click();
    await page.getByLabel("What should change here?").fill(words);
    await page.getByRole("button", { name: "Keep as a note" }).click();
  }
  // Notes are typed words: they stay.
  await page.reload();
  await expect(page.getByRole("region", { name: "Your note" })).toHaveCount(2);
  // A new line above moves them, and Claude Code hears the numbers of now.
  await page.getByRole("button", { name: "Edit", exact: true }).click();
  const text = page.getByRole("textbox", { name: "Text of src/user/name.ts" });
  await text.press("Control+Home");
  await text.pressSequentially("// mine\n");
  await text.press("Control+s");
  await expect(page.getByText("It is saved.")).toBeVisible();
  await page.getByRole("button", { name: "Give 2 notes to Claude Code" }).click();
  await expect(page.getByText("src/user/name.ts:12: refuse an empty name").first()).toBeVisible();
});

test("while Claude Code writes, it can be stopped, and the words stay", async ({ page }) => {
  await page.goto("/?mock=wait#/");
  await page.setViewportSize(wide);
  await page.goto(`/?mock=wait#${code}`);
  await page.getByRole("button", { name: /^Line 11:/ }).click();
  await page.getByLabel("What should change here?").fill("refuse an empty name");
  await page.getByRole("button", { name: "Change it now" }).click();
  await page.getByRole("button", { name: "Stop", exact: true }).click();
  await expect(page.getByRole("button", { name: "Change it now" })).toBeVisible();
  await expect(page.getByLabel("What should change here?")).toHaveValue("refuse an empty name");
});

test("files and folders are ticked, found by a word, and every file can be read", async ({ page }) => {
  await open(page, code, wide);
  await page.getByRole("checkbox", { name: "Commit all in src/user" }).uncheck();
  await expect(page.getByRole("checkbox", { name: "Commit src/user/name.ts" })).not.toBeChecked();
  await expect(page.getByRole("button", { name: "Commit 1 file" })).toBeVisible();
  await page.getByRole("button", { name: "All", exact: true }).click();
  await page.getByRole("searchbox", { name: "Find a file" }).fill("tax");
  await file(page, "tax.ts").click();
  await expect(lines(page).getByText("export const RATE = 0.19;")).toBeVisible();
  await expect(page.getByLabel("Ask about tax.ts, or say what to change")).toBeVisible();
});

test("a new key is not ticked, and says what it means when it is", async ({ page }) => {
  await page.goto("/?mock=secret#/");
  await page.setViewportSize({ width: 960, height: 600 });
  await page.goto(`/?mock=secret#${code}`);
  const key = page.getByRole("checkbox", { name: "Commit test/server.key" });
  await expect(key).not.toBeChecked();
  await expect(key).toHaveAccessibleDescription("May hold secrets");
  await expect(page.getByRole("checkbox", { name: "Commit all in test" })).toBeChecked({ indeterminate: true });
  await expect(page.getByRole("button", { name: "Commit 2 files" })).toBeVisible();
  await key.check();
  const told = page.getByText("test/server.key may hold secrets. After a push nobody can take it back.");
  await told.scrollIntoViewIfNeeded();
  await expect(told).toBeVisible();
  expect(await cut(page)).toEqual([]);
  for (const theme of ["dark", "light"] as const) {
    await showTheme(page, theme);
    await page.waitForTimeout(300);
    expect(await contrast(page)).toEqual([]);
  }
  await page.getByLabel("Message").fill("chore: a key for the tests");
  await page.getByRole("button", { name: "Commit 3 files" }).click();
  await trust(page);
  await expect(page.getByRole("button", { name: "Undo the commit" })).toBeVisible();
});

test("four hundred changed files open without waiting", async ({ page }) => {
  await page.setViewportSize(wide);
  await page.addInitScript(() => localStorage.setItem("lodestone.lastWorkspace", "ws0001"));
  await page.goto(`/?mock=many#/p/pr0004/branches`);
  await expect(page.getByRole("link", { name: /^Code/ })).toBeVisible();
  await page.getByRole("link", { name: /^Code/ }).click();
  await expect(page.getByText("0 of 401 looked at")).toBeVisible();
  const took = await page.evaluate(async () => {
    const all = [...document.querySelectorAll<HTMLElement>(".filerow > button[aria-current]")];
    const from = performance.now();
    all[5]!.click();
    await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
    return performance.now() - from;
  });
  expect(took).toBeLessThan(400);
});

for (const size of [wide, { width: 960, height: 600 }, { width: 640, height: 410 }]) {
  test(`the code fits a window of ${size.width} x ${size.height}, and can be read in both themes`, async ({ page }) => {
    await open(page, code, size);
    await file(page, "name.ts").click();
    await page.getByRole("button", { name: /^Line 11:/ }).click();
    await page.getByLabel("What should change here?").fill("Refuse an empty name");
    expect(await cut(page)).toEqual([]);
    for (const theme of ["dark", "light"] as const) {
      await showTheme(page, theme);
      await page.waitForTimeout(300);
      expect(await contrast(page)).toEqual([]);
    }
  });
}

test("the keyboard alone finds a change, asks at a line and goes on", async ({ page }) => {
  await open(page, code, wide);
  await page.getByRole("button", { name: /^Line 8:/ }).focus();
  for (let i = 0; i < 3; i += 1) await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(page.getByLabel("What should change here?")).toBeFocused();
  await page.keyboard.type("refuse an empty name");
  // Words that were typed are not lost by a key.
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: /^Line 11:/ })).toBeFocused();
  await expect(page.getByLabel("What should change here?")).toHaveValue("refuse an empty name");
  await page.getByRole("button", { name: "Cancel" }).press("Enter");
  await expect(page.getByLabel("What should change here?")).toHaveCount(0);
  await expect.poll(() => focused(page)).not.toContain("BODY");
  // F7 goes over the end of a file into the next one.
  await page.keyboard.press("F7");
  await expect(page.getByRole("heading", { name: "test/name.test.ts" })).toBeVisible();
});

const branches = "/p/pr0004/branches";
const branch = (page: Page, name: string) => page.getByRole("listitem", { name }).getByRole("button");

test("one branch is pulled onto another, and nothing is merged before the user says so", async ({ page }) => {
  await open(page, branches, wide);
  await branch(page, "develop").dragTo(branch(page, "main"));
  const dialog = page.getByRole("dialog", { name: "Merge branches" });
  await expect(dialog.getByRole("combobox", { name: "Take everything from" })).toContainText("develop");
  await expect(dialog.getByRole("combobox", { name: "Bring it into" })).toContainText("main");
  await dialog.getByRole("button", { name: "Merge", exact: true }).click();
  await trust(page);
  // It is not checked out, and what comes next is about it all the same.
  await branch(page, "main").click();
  const about = page.getByRole("region", { name: "About main" });
  await expect(about).toContainText("1 commit not pushed");
  await about.getByRole("button", { name: "Undo the last merge" }).click();
  await about.getByRole("button", { name: "Go back to before the merge" }).click();
  await expect(about).toContainText("Pushed.");
});

test("a branch of a colleague is found, switched to and renamed", async ({ page }) => {
  await open(page, branches, wide);
  await page.getByRole("searchbox", { name: "Find a branch" }).fill("tax");
  await branch(page, "feat/tax").click();
  const about = page.getByRole("region", { name: "About feat/tax" });
  await expect(about).toContainText("Only origin has it");
  await about.getByRole("button", { name: "Switch to it" }).click();
  await trust(page);
  await expect(about).toContainText("You are here");
  await about.getByRole("button", { name: "Rename" }).click();
  await page.getByRole("dialog").getByLabel("Name").fill("feat/taxes");
  await page.getByRole("dialog").getByRole("button", { name: "Rename" }).click();
  await expect(page.getByRole("region", { name: "About feat/taxes" })).toContainText("You are here");
});

for (const size of [wide, { width: 960, height: 600 }, { width: 640, height: 410 }]) {
  test(`the branches fit a window of ${size.width} x ${size.height}, and can be read in both themes`, async ({ page }) => {
    await open(page, branches, size);
    await expect(branch(page, "main")).toBeVisible();
    expect(await cut(page)).toEqual([]);
    await branch(page, "develop").click();
    await expect(page.getByRole("region", { name: "About develop" })).toBeVisible();
    expect(await cut(page)).toEqual([]);
    for (const theme of ["dark", "light"] as const) {
      await showTheme(page, theme);
      await page.waitForTimeout(300);
      expect(await contrast(page)).toEqual([]);
    }
  });
}
