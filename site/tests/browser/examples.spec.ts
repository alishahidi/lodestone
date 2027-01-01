import { calm, expect, test } from "./support";

calm();

test("Live: the question waits for an answer, and both answers work", async ({ visit }) => {
  const page = await visit();
  const asking = page.locator("[data-run]").first();
  await expect(asking.locator("[data-run-question]")).toBeVisible();
  await asking.locator("[data-run-answer=yes]").click();
  await expect(asking.locator("[data-run-status]")).toHaveText("done");
  await expect(asking.locator("[data-run-question]")).toBeHidden();
  await expect(page.locator("[data-live-told]")).toHaveText("Allowed. BIL-32 goes on.");
  await page.reload();
  await asking.locator("[data-run-answer=no]").click();
  await expect(asking.locator("[data-run-status]")).toHaveText("needs human");
});

test("a request: three kinds, and the other ways", async ({ visit }) => {
  const page = await visit();
  const main = page.locator("[data-request-main]");
  await page.click("[data-request-choice=open]");
  await expect(main).toHaveText("Do it now");
  await expect(page.locator("[data-understood]")).toContainText("What should be different?");
  await page.click("[data-request-choice=ask]");
  await expect(main).toHaveText("Get the answer");
  await expect(page.locator("[data-ways-button]")).toBeHidden();
  await page.click("[data-request-choice=big]");
  await page.click("[data-ways-button]");
  await expect(page.locator("[data-ways]")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-ways]")).toBeHidden();
  await expect(page.locator("[data-ways-button]")).toBeFocused();
});

test("the plan: every answer changes it, and it starts when it is approved", async ({ visit }) => {
  const page = await visit();
  for (const name of ["currencies", "rates", "moment"]) {
    const answer = page.locator(`input[name=${name}]`).nth(1);
    await answer.check();
    await expect(page.locator(`[data-answer=${name}]`)).toHaveText(await answer.inputValue());
  }
  await page.click("[data-approve]");
  await expect(page.locator("[data-plan-state]")).toHaveText("work has started");
  await expect(page.locator("[data-tasks] .st-run")).toHaveCount(1);
  await expect(page.locator("input[name=rates]").first()).toBeDisabled();
  await page.click("[data-approve]");
  await expect(page.locator("[data-plan-state]")).toHaveText("wait for your approval");
});

test("the conversation: a command is allowed, and projects are approved one by one or all", async ({ visit }) => {
  const page = await visit();
  await page.locator("[data-permission-answer]").first().click();
  await expect(page.locator("[data-permission-result]")).toHaveText("Allowed once. The task goes on.");
  await expect(page.locator("[data-permission-result]")).toBeFocused();
  await page.locator("[data-approve-one]").first().click();
  await expect(page.locator("[data-approval-state].st-done")).toHaveCount(1);
  await page.click("[data-approve-all]");
  await expect(page.locator("[data-approval-state].st-done")).toHaveCount(3);
  await expect(page.locator("[data-approve-all]")).toBeHidden();
});

test("git: take out, commit, merge, undo and push", async ({ visit }) => {
  const page = await visit();
  const next = page.locator("[data-git-next]");
  const back = page.locator("[data-git-back-button]");
  await page.click("[data-take-out]");
  await expect(page.locator("[data-git-empty]")).toHaveText("BIL-52 is out of your folder. Its work is kept.");
  await page.click("[data-take-out]");
  await page.click("[data-commit]");
  await expect(next).toHaveText("Merge into develop");
  await expect(next).toBeFocused();
  await next.click();
  await expect(next).toHaveText("Merge it now");
  await next.click();
  await expect(next).toHaveText("Push develop");
  await back.click();
  await expect(next).toHaveText("Merge into develop");
  for (let i = 0; i < 4; i++) await next.click();
  await expect(page.locator("[data-git-facts]")).toContainText("everything pushed");
  await expect(next).toBeHidden();
  await back.click();
  await expect(page.locator("[data-commit]")).toBeVisible();
});

test("a merge: nothing happens before it is decided, then it is tried, finished and undone", async ({ visit }) => {
  const page = await visit();
  const finish = page.locator("[data-merge-finish]");
  const outcome = page.locator("[data-merge-outcome]");
  await finish.click({ force: true });
  await expect(finish).toHaveText("Finish the merge");
  await page.locator("[data-merge] input").nth(2).check();
  await expect(page.locator("[data-merge-code]")).toHaveText("total = cur.round(total.max(ZERO));");
  await page.click("[data-merge-try]");
  await expect(outcome).toHaveText("Tests");
  await finish.click();
  await finish.click();
  await expect(outcome).toHaveText("Merged");
  await finish.click();
  await expect(finish).toHaveText("Finish the merge");
});

test("knowledge: links and a proposal", async ({ visit }) => {
  const page = await visit();
  await page.click("button[data-link=config]");
  await expect(page.locator("[data-link-note]")).toContainText("come from infra");
  await expect(page.locator("path.on")).toHaveCount(2);
  await page.click("[data-reject]");
  await expect(page.locator("[data-proposal-outcome]")).toHaveText("rejected");
  await page.click("[data-accept]");
  await expect(page.locator("[data-proposal-outcome]")).toHaveText("accepted");
});

test("the window: theme, size, direction and palette", async ({ visit }) => {
  const page = await visit();
  const app = page.locator("[data-window]");
  await page.click("[data-choice=theme] [data-value=dark]");
  await expect(app).toHaveClass(/dark/);
  await page.click('[data-choice=size] [data-value="1.15"]');
  await expect(app).toHaveCSS("--zoom", "1.15");
  await page.click("[data-choice=direction] [data-value=rtl]");
  await expect(page.locator("[data-window-task]")).toHaveAttribute("dir", "rtl");

  await page.focus("[data-palette-button]:visible");
  await page.keyboard.press("Control+k");
  await expect(page.locator("[data-palette-input]")).toBeFocused();
  await page.keyboard.type("nothing like this");
  await expect(page.locator("[data-palette-none]")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-palette]")).toBeHidden();
  await expect(page.locator("[data-palette-button]:visible")).toBeFocused();
  await page.keyboard.press("Enter");
  await page.keyboard.type("light");
  await expect(page.locator("[data-palette-entry]:visible")).toHaveCount(1);
  await page.keyboard.press("Enter");
  await expect(app).toHaveClass(/light/);
});

test("the menu closes after a choice and with Escape", async ({ visit }) => {
  const page = await visit();
  const menu = page.locator("[data-menu]");
  await menu.locator("summary").click();
  await page.keyboard.press("Escape");
  await expect(menu).not.toHaveAttribute("open");
  await menu.locator("summary").click();
  await menu.locator("a[href='#git']").click();
  await expect(menu).not.toHaveAttribute("open");
  await expect(page.locator("#git h2").first()).toBeInViewport();
});

test("a command is copied", async ({ context, visit }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  const page = await visit("preview");
  const command = page.locator("[data-command]").first();
  await command.locator("[data-copy]").click();
  await expect(command.locator("[data-copy]")).toHaveText("Copied");
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(await command.locator("code").innerText());
});

test("after going away and back, every example fits its answers", async ({ visit }) => {
  const page = await visit();
  await page.locator("input[name=rates]").nth(1).check();
  await page.locator("[data-merge] input").nth(1).check();
  await visit("nothing", "robots.txt");
  await page.goBack();
  const answer = page.locator("input[name=rates]:checked");
  await expect(page.locator("[data-answer=rates]")).toHaveText(await answer.inputValue());
  const isDecided = (await page.locator("[data-merge] input:checked").count()) > 0;
  await expect(page.locator("[data-merge-finish]")).toHaveAttribute("aria-disabled", String(!isDecided));
});
