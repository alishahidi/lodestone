import { expect, test, type Page } from "@playwright/test";
import { trustAll } from "./page";

// Design review helper, not part of CI: `SHOTS=1 pnpm exec playwright test screenshots`.
// Writes one PNG per screen, theme and window size to $SHOTS_DIR (default: test-results/shots).
// Names start with the design's file name in docs/design/screens, so the two can be put side by side.
const dir = process.env.SHOTS_DIR ?? "test-results/shots";

test.skip(!process.env.SHOTS, "set SHOTS=1 to take design screenshots");

const looks = [
  { suffix: "", theme: "Dark", width: 1280, height: 820 },
  { suffix: "-light", theme: "Light", width: 1280, height: 820 },
  { suffix: "-small", theme: "Dark", width: 1024, height: 700 },
  { suffix: "-small-light", theme: "Light", width: 1024, height: 700 },
];

const request =
  "Customers want to be billed in their own currency. Support multi-currency invoicing across the API, reports and PDFs.";

const notes = `Notes from Thursday

- we keep getting bitten by floats, all money must be minor units from now on
- never edit an old migration, add a new one
- after a run stops please run the tests of whatever changed
- mobile will consume invoice.paid instead of polling
- someone needs to delete the old /v1/invoices endpoint in January`;

for (const { suffix, theme, width, height } of looks) {
  /** Opens a route with the theme set the way a user sets it. The mock starts fresh on every load. */
  const open = async (page: Page, route: string, mock = "") => {
    await page.setViewportSize({ width, height });
    // Acme Platform, the mock's first workspace, as the one used last.
    await page.addInitScript(() => localStorage.setItem("lodestone.lastWorkspace", "ws0001"));
    await page.goto(`/${mock && `?mock=${mock}`}#/settings`);
    await page.getByRole("button", { name: theme, exact: true }).click();
    await expect(page.getByRole("button", { name: theme, exact: true })).toHaveAttribute("aria-pressed", "true");
    await page.evaluate((r) => (window.location.hash = r), route);
  };

  const shot = async (page: Page, name: string) => {
    await page.waitForTimeout(300);
    // Nothing may be wider than the window: only the view scrolls, and only down.
    const overflow = await page.locator("#main").evaluate((el) => el.scrollWidth - el.clientWidth);
    expect(overflow, `${name} scrolls sideways`).toBeLessThanOrEqual(0);
    await page.screenshot({ path: `${dir}/${name}${suffix}.png` });
  };

  test(`workspace screens${suffix}`, async ({ page }) => {
    await open(page, "/workspaces");
    await expect(page.getByRole("heading", { name: "Workspaces" })).toBeVisible();
    await shot(page, "Workspaces");
    await page.getByRole("button", { name: "Delete Side projects" }).click();
    await shot(page, "Workspaces-delete");
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "New workspace" }).click();
    await shot(page, "Workspaces-create");
    await page.keyboard.press("Escape");

    await page.getByRole("table").getByRole("link", { name: "Acme Platform" }).click();
    await expect(page.getByRole("table", { name: "Projects" })).toBeVisible();
    await shot(page, "Main");
    const nav = page.getByRole("navigation", { name: "Main" });
    await nav.getByRole("button", { name: "Collapse", exact: true }).click();
    await page.waitForTimeout(900); // the logo closes in 760 ms
    await shot(page, "HomeRail");
    expect((await nav.boundingBox())?.width).toBe(48);
    await nav.getByRole("button", { name: "Expand", exact: true }).click();
    await page.waitForTimeout(900);
    await page.getByRole("button", { name: "Tiles" }).click();
    await shot(page, "HomeTiles");

    await nav.getByRole("link", { name: /^Projects/ }).click();
    await expect(page.getByRole("heading", { name: "Projects" })).toBeVisible();
    await shot(page, "Projects");
    await page.getByRole("button", { name: "Add project" }).click();
    await shot(page, "Projects-add");
    await page.keyboard.press("Escape");

    await page.getByRole("table").getByRole("link", { name: "billing-api" }).click();
    await expect(page.getByText("31 of 48")).toBeVisible();
    await shot(page, "Overview");
    await page.getByRole("tab", { name: "Settings" }).click();
    await page.getByRole("button", { name: "Edit project" }).click();
    await shot(page, "Project-edit");
    await page.keyboard.press("Escape");
  });

  test(`budget screens${suffix}`, async ({ page }) => {
    await open(page, "/w/ws0001/budget");
    await expect(page.getByText("1.24M tokens today, about $9.80")).toBeVisible();
    await shot(page, "Budget");
    await page.locator("#main").evaluate((el) => el.scrollTo(0, el.scrollHeight));
    await shot(page, "Budget-limits");
    await page.getByRole("button", { name: "By project" }).click();
    await page.getByRole("button", { name: "Show table" }).click();
    await page.locator("#main").evaluate((el) => el.scrollTo(0, 0));
    await shot(page, "Budget-table");
    await page.getByRole("button", { name: "Change the limit: billing-api, monthly" }).click();
    await shot(page, "Budget-change");
    await page.keyboard.press("Escape");
    await page.evaluate(() => (window.location.hash = "/p/pr0004/budget"));
    await expect(page.getByRole("region", { name: "Most expensive tasks" })).toBeVisible();
    await shot(page, "ProjectBudget");
    // Without limits, and without anything used.
    await page.evaluate(() => (window.location.hash = "/w/ws0002/budget"));
    await expect(page.getByText("Nothing was used in these days.")).toBeVisible();
    await shot(page, "Budget-new");
  });

  test(`library screens${suffix}`, async ({ page }) => {
    await open(page, "/w/ws0001/library");
    const kinds = page.getByRole("navigation", { name: "Kinds" });
    await expect(page.getByRole("form", { name: "Java style" })).toBeVisible();
    await shot(page, "Library");
    for (const [kind, name] of [["Agents", "LibraryAgents"], ["Hooks", "LibraryHooks"], ["MCP servers", "Library-servers"], ["Requests", "Library-requests"]] as const) {
      await kinds.getByRole("button", { name: kind }).click();
      if (kind === "Hooks") await page.getByRole("button", { name: /^Test changed modules/ }).click();
      await shot(page, name);
    }
    await page.getByRole("button", { name: "New requests" }).click();
    await shot(page, "Library-new");
    for (const tab of ["Precedence", "Apply", "Drift"]) {
      await page.getByRole("tab", { name: tab }).click();
      if (tab !== "Precedence") await expect(page.getByText("infra").nth(1)).toBeVisible();
      await shot(page, `Library${tab}`);
    }
    await page.getByRole("tab", { name: "Apply" }).click();
    await page.getByRole("button", { name: /^web-app/ }).click();
    await page.getByRole("button", { name: /CLAUDE\.md/ }).click();
    await shot(page, "LibraryApply-by-hand");
    await page.getByRole("button", { name: /^Apply to/ }).click();
    await expect(page.getByText("Library applied")).toBeVisible();
    await shot(page, "LibraryApply-done");
    await page.getByRole("tab", { name: "Effective instructions" }).click();
    await page.getByLabel("File path").fill("src/main/java/acme/db/InvoiceRepository.java");
    await expect(page.getByText(/tokens/)).toBeVisible();
    await shot(page, "LibraryEffective");
    await page.getByRole("tab", { name: "Packs" }).click();
    await expect(page.getByText("accessible-ui")).toBeVisible();
    await shot(page, "LibraryPacks");
    await page.getByLabel("Folder or git URL").fill("/home/you/old-setup");
    await page.getByRole("button", { name: "Preview pack" }).click();
    await page.getByRole("button", { name: /^Tests/ }).click();
    await shot(page, "LibraryPacks-review");
    await open(page, "/p/pr0006/library");
    await page.getByRole("button", { name: /overridden here/ }).click();
    await shot(page, "ProjectLibrary");
    await open(page, "/w/ws0002/library");
    await shot(page, "Library-empty");
  });

  test(`inbox screens${suffix}`, async ({ page }) => {
    await open(page, "/w/ws0001/inbox");
    await expect(page.getByText("architecture-chat.txt")).toBeVisible();
    await page.getByRole("button", { name: /^Message from shared-lib, waits for a task/ }).click();
    await expect(page.getByRole("button", { name: "Send to BIL-32 now" })).toBeVisible();
    await shot(page, "Inbox-message");
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "Add files" }).click();
    await page.getByLabel("Or paste text").fill(notes);
    await shot(page, "Inbox");
    await page.getByRole("button", { name: "Read and propose" }).click();
    await expect(page.getByRole("heading", { name: /^Reading/ })).toBeVisible();
    await shot(page, "Inbox-reading");
    await expect(page.getByRole("heading", { name: "Money without floats" })).toBeVisible();
    await shot(page, "InboxReview");
    await page.getByRole("button", { name: "Accept all" }).click();
    await expect(page.getByRole("heading", { name: "Test after each run" })).toBeVisible();
    await shot(page, "InboxReview-program");
    await page.getByRole("button", { name: "Edit" }).click();
    await shot(page, "InboxReview-edit");
    await page.getByRole("button", { name: "Cancel" }).click();
    await page.getByRole("button", { name: "Accept", exact: true }).click();
    await page.getByRole("button", { name: "Apply 5 accepted" }).click();
    await expect(page.getByRole("checkbox", { name: "Write into docs-site" })).toBeChecked();
    await shot(page, "InboxApply");
    await page.getByRole("button", { name: "Write these files" }).click();
    await expect(page.getByText("5 proposals taken over")).toBeVisible();
    await shot(page, "InboxApply-done");
    await page.evaluate(() => (window.location.hash = "/p/pr0004"));
    await expect(page.getByText("From the Inbox")).toBeVisible();
    await shot(page, "Overview-drafts");
    await open(page, "/w/ws0002/inbox");
    await shot(page, "Inbox-empty");
    await open(page, "/w/ws0001/library");
    await expect(page.getByRole("button", { name: "Align everything" })).toBeVisible();
    await shot(page, "Library-align");
    await page.getByRole("button", { name: "Align everything" }).click();
    await expect(page.getByRole("heading", { name: "3 proposals for your library" })).toBeVisible();
    await shot(page, "InboxAlign");
  });

  test(`workspace task screens${suffix}`, async ({ page }) => {
    await open(page, "/w/ws0001/changes/new");
    const request = page.getByLabel("What should change across your projects?");
    await request.fill("Rename the field amount to amountMinor across billing-api, the web app and shared-lib. Values become minor units.");
    await shot(page, "ChangeSet");
    await page.getByRole("checkbox", { name: /^docs-site/ }).check();
    await page.getByRole("button", { name: "Plan the change set" }).click();
    await expect(page.getByText("Claude Code looks into 4 projects")).toBeVisible();
    await shot(page, "ChangeSet-planning");
    await expect(page.getByText("about 240k tokens")).toBeVisible();
    await shot(page, "ChangeSetPlan");
    await page.getByText("2 criteria, about 100k tokens").click();
    await shot(page, "ChangeSetPlan-details");
    await page.getByRole("button", { name: "Approve only" }).click();
    await page.getByRole("button", { name: "Start", exact: true }).waitFor();
    await shot(page, "ChangeSetLive-before");
    await page.getByRole("link", { name: "Plan", exact: true }).click();
    await expect(page.getByText("What comes next")).toBeVisible();
    await shot(page, "ChangeSetPlan-approved");
    await page.getByRole("link", { name: "Live", exact: true }).last().click();
    await page.getByRole("button", { name: "Start", exact: true }).click();
    await trustAll(page);
    await expect(page.getByRole("article", { name: /^BIL-/ })).toContainText("in progress");
    await shot(page, "ChangeSetLive");
    await expect(page.getByText("Verified together: the contract tests passed")).toBeVisible({ timeout: 20_000 });
    await shot(page, "ChangeSetLive-together");
    await page.getByRole("link", { name: "Finish and review" }).click();
    await expect(page.getByRole("region", { name: /^Diff of / }).first()).toBeVisible();
    await shot(page, "ChangeSetReview");
    await page.getByRole("button", { name: "Roll back web-app" }).click();
    await expect(page.getByText("May not fit together")).toBeVisible();
    await expect(page.getByRole("button", { name: "Undo rollback of web-app" })).toHaveAttribute("aria-disabled", "false", { timeout: 10_000 });
    await shot(page, "ChangeSetReview-rolled-back");
    await page.getByRole("button", { name: "Approve the remaining 2" }).click();
    await expect(page.getByText("What comes next")).toBeVisible();
    await shot(page, "ChangeSetReview-decided");
    await page.getByRole("link", { name: "Back to Home" }).click();
    await page.getByRole("heading", { name: "Workspace tasks" }).scrollIntoViewIfNeeded();
    await shot(page, "Main-workspace-tasks");
  });

  test(`links screens${suffix}`, async ({ page }) => {
    await open(page, "/w/ws0001/links");
    await expect(page.getByLabel("Contract note: Invoices REST v2")).toHaveCount(0);
    await page.getByRole("button", { name: /^web-app calls its API/ }).click();
    await expect(page.getByLabel("Contract note: Invoices REST v2")).toBeVisible();
    await shot(page, "Links");
    await page.getByRole("button", { name: "Detect again" }).click();
    await expect(page.getByText("2 links found")).toBeVisible();
    await shot(page, "Links-found");
    await page.getByRole("button", { name: "Choose tasks" }).click();
    await expect(page.getByRole("checkbox", { name: /BIL-32/ })).toBeChecked();
    await shot(page, "Links-tasks");
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "Add link" }).click();
    await shot(page, "Links-add");
    await open(page, "/w/ws0002/links");
    await expect(page.getByRole("button", { name: "Detect links" })).toBeVisible();
    await shot(page, "Links-empty");
  });

  test(`workspace board${suffix}`, async ({ page }) => {
    await open(page, "/w/ws0001/board");
    await expect(page.locator("a.task").first()).toBeVisible();
    await shot(page, "Board");
    await page.getByLabel("Filter tasks").fill("bil");
    await shot(page, "Board-filter");
    await page.getByLabel("Filter tasks").fill("nothing like this");
    await shot(page, "Board-none");
  });

  test(`board screens${suffix}`, async ({ page }) => {
    await open(page, "/p/pr0004/board");
    await expect(page.getByText("BIL-35")).toBeVisible();
    await shot(page, "ProjectBoard");
    const first = await page.getByRole("listitem").filter({ hasText: "BIL-35" }).boundingBox();
    if (!first) throw new Error("no task");
    await page.mouse.move(first.x + 40, first.y + 20);
    await page.mouse.down();
    await page.mouse.move(first.x + 50, first.y + first.height + 20, { steps: 5 });
    await shot(page, "ProjectBoard-drag");
    await page.mouse.up();
    for (const rail of ["Failed", "Blocked", "Skipped"]) await page.getByRole("button", { name: new RegExp(`^${rail}`) }).click();
    await page.getByRole("region", { name: "Skipped" }).scrollIntoViewIfNeeded();
    await shot(page, "ProjectBoard-rails");
    await open(page, "/p/pr0012/board");
    await expect(page.getByText(/No tasks yet/)).toBeVisible();
    await shot(page, "ProjectBoard-empty");
  });

  test(`task drawer${suffix}`, async ({ page }) => {
    await open(page, "/p/pr0004/board?task=task-32");
    const drawer = page.getByRole("dialog");
    await expect(drawer.getByRole("log")).toContainText("One test fails");
    await shot(page, "Drawer");
    for (const [tab, name] of [["Context packet", "DrawerPacket"], ["Diff", "DrawerDiff"], ["Verifier", "DrawerVerifier"], ["History", "DrawerHistory"]] as const) {
      await drawer.getByRole("tab", { name: tab }).click();
      await shot(page, name);
    }
    await open(page, "/p/pr0004/board?task=task-44");
    await page.getByRole("dialog").getByRole("button", { name: /Say something and try again/ }).click();
    await shot(page, "Drawer-retry");
    await page.keyboard.press("Escape");
    await page.getByRole("dialog").getByRole("button", { name: /Mark as done/ }).click();
    await expect(page.getByText(/there is no commit/)).toBeVisible();
    await shot(page, "Drawer-done");
  });

  test(`live screens${suffix}`, async ({ page }) => {
    await open(page, "/w/ws0001/live");
    await expect(page.getByRole("log")).toHaveCount(3);
    await shot(page, "Live");
    await page.getByRole("button", { name: "List" }).click();
    await shot(page, "Live-list");
    await open(page, "/w/ws0001");
    await expect(page.getByRole("link", { name: /BIL-32/ })).toBeVisible();
    await shot(page, "Home-running");
    await open(page, "/p/pr0004");
    await expect(page.getByRole("link", { name: /BIL-32/ })).toBeVisible();
    await shot(page, "Overview-running");
  });

  test(`a message to a session${suffix}`, async ({ page }) => {
    await open(page, "/w/ws0001/live");
    const pane = page.getByRole("article", { name: "BIL-32 live" });
    const box = pane.getByRole("textbox");
    const waiting = pane.getByRole("list", { name: "Messages that wait" });
    await box.fill("Keep the old header too.");
    await box.press("Enter");
    await expect(waiting).toBeVisible();
    await expect(waiting).toHaveCount(0, { timeout: 10_000 });
    await expect(pane.locator(".ln.you")).toBeVisible();
    await box.fill("And say so in the README.");
    await box.press("Enter");
    await expect(waiting).toBeVisible();
    await shot(page, "Live-message");
    await pane.getByRole("button", { name: /^Pause/ }).click();
    await expect(pane.getByRole("button", { name: /^Resume/ })).toBeVisible({ timeout: 10_000 });
    await shot(page, "Live-paused");
    await pane.getByRole("link", { name: "BIL-32" }).click();
    await expect(page.getByRole("dialog").getByRole("button", { name: /^Resume/ })).toBeVisible();
    await shot(page, "Drawer-paused");
    await page.keyboard.press("Escape");
    await page.getByRole("link", { name: /^Live/ }).click();
    await page.getByRole("button", { name: "Cancel BIL-32" }).click();
    await page.getByRole("textbox", { name: "Why?" }).fill("It changes the wrong filter.");
    await shot(page, "Live-cancel");
    await page.getByRole("button", { name: "Keep it" }).click();
    await page.getByRole("button", { name: "Pause all" }).click();
    await expect(page.getByRole("button", { name: /^Resume SHA/ })).toBeVisible({ timeout: 10_000 });
    await shot(page, "Live-all-paused");
    await open(page, "/w/ws0001/live", "many");
    await page.getByRole("button", { name: "Cancel BIL-32" }).click();
    await page.getByRole("button", { name: "Cancel the task" }).click();
    await expect(page.getByRole("button", { name: "Cancelling BIL-32" })).toBeVisible();
    await shot(page, "Live-cancelling");
  });

  test(`checkpoints${suffix}`, async ({ page }) => {
    await open(page, "/w/ws0001/live");
    await page.getByRole("button", { name: "Checkpoints of BIL-32" }).click();
    await expect(page.getByText("Start of attempt 2")).toBeVisible();
    await shot(page, "Live-checkpoints");
    await open(page, "/w/ws0001/live", "many");
    await page.getByRole("button", { name: "Checkpoints of BIL-32" }).click();
    await expect(page.getByText(/^IdempotentInvoice/).last()).toBeVisible();
    await shot(page, "Live-checkpoints-many");
    await open(page, "/p/pr0004/board?task=task-32");
    await page.getByRole("dialog").getByRole("tab", { name: "History" }).click();
    await page.getByRole("heading", { name: /^Checkpoints/ }).scrollIntoViewIfNeeded();
    await shot(page, "DrawerHistory-checkpoints");
    await page.getByRole("button", { name: /^Go back to here: Start of attempt 2/ }).click();
    await shot(page, "Drawer-go-back");
    await open(page, "/w/ws0001/live");
    await page.getByRole("button", { name: "Checkpoints of BIL-32" }).click();
    await page.getByRole("button", { name: "Go back to here" }).click();
    await expect(page.getByText("Its files are back at a checkpoint.")).toBeVisible();
    await shot(page, "Live-went-back");
  });

  test(`circles and subagents${suffix}`, async ({ page }) => {
    await open(page, "/w/ws0001/live", "circles");
    await page.getByRole("button", { name: "Show all 4" }).click();
    const stopped = page.getByRole("region", { name: "WEB-19 needs you" });
    await expect(stopped.getByRole("button", { name: "Roll back 2 steps" })).toHaveAttribute("aria-disabled", "false");
    await expect(page.getByRole("log").first()).toContainText("The 409 answer has its own part now.", { timeout: 15_000 });
    await shot(page, "Live-circles");
    await stopped.getByRole("button", { name: "Say something and try again" }).click();
    await shot(page, "Live-circles-retry");
    await page.keyboard.press("Escape");
    await page.getByRole("link", { name: "Open WEB-19" }).click();
    await expect(page.getByRole("dialog").getByRole("button", { name: "Roll back 2 steps" })).toBeVisible();
    await shot(page, "Drawer-circles");
    // Nothing runs, and it still says so.
    await page.keyboard.press("Escape");
    await page.evaluate(async () => {
      const tauri = (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, args: object) => Promise<unknown> } }).__TAURI_INTERNALS__;
      await Promise.all(["task-32", "task-SHA10", "task-WEB23"].map((taskId) => tauri.invoke("task_cancel", { taskId, reason: "" })));
    });
    await page.getByRole("link", { name: /^Live/ }).click();
    await expect(page.getByRole("link", { name: "Open projects" })).toBeVisible({ timeout: 10_000 });
    await shot(page, "Live-circles-empty");
  });

  test(`a session asks${suffix}`, async ({ page }) => {
    await open(page, "/w/ws0001/live", "ask");
    const ask = page.getByRole("region", { name: /asks$/ });
    const settled = () => expect(page.getByRole("button", { name: "Allow once" })).toHaveAttribute("aria-disabled", "false");
    await expect(ask).toBeVisible();
    await settled();
    await shot(page, "Live-ask");
    await open(page, "/w/ws0001", "ask");
    await expect(page.getByText(/asks to run a command/)).toHaveCount(2);
    await shot(page, "Home-ask");
    await page.getByRole("link", { name: /^Answer/ }).first().click();
    await expect(page.getByRole("dialog").getByRole("button", { name: "Allow once" })).toBeVisible();
    await settled();
    await shot(page, "Drawer-ask");
    for (const allowed of [1, 2]) {
      await expect(page.getByRole("button", { name: "Deny" }), `question ${allowed}`).toHaveAttribute("aria-disabled", "false");
      await page.getByRole("button", { name: "Deny" }).click();
    }
    await expect(ask).toHaveCount(0);
  });

  test(`plan screens${suffix}`, async ({ page }) => {
    const box = page.getByRole("textbox", { name: /What do you want to build/ });
    await open(page, "/p/pr0004/plan");
    await expect(box).toBeVisible();
    await shot(page, "Plan-empty");
    await box.fill(request);
    await page.getByRole("button", { name: "Size this request" }).click();
    await expect(page.getByRole("button", { name: "Cancel" })).toBeVisible();
    await shot(page, "Plan-sizing");
    await expect(page.getByRole("radio", { name: /Large/ })).toBeChecked();
    await box.blur();
    await shot(page, "Plan");
    await page.getByRole("radio", { name: /Medium/ }).click();
    await box.fill(`${request} Start with EUR and USD.`);
    await shot(page, "Plan-changed");

    await open(page, "/p/pr0004/plan", "retry");
    await box.fill(request);
    await page.getByRole("button", { name: "Size this request" }).click();
    await expect(page.getByRole("status").filter({ hasText: "Asking once more" })).toBeAttached();
    await shot(page, "Plan-asked-again");
    for (const [mock, name] of [
      ["wait", "Plan-waiting"],
      ["lost", "Plan-connection-lost"],
    ] as const) {
      await open(page, "/p/pr0004/plan", mock);
      await box.fill(request);
      await page.clock.install();
      await page.getByRole("button", { name: "Size this request" }).click();
      await page.clock.fastForward("01:20");
      await expect(page.getByText(/^1 min 2\d s, /)).toBeVisible();
      await shot(page, name);
    }
    await open(page, "/p/pr0004/plan", "error");
    await box.fill(request);
    await page.getByRole("button", { name: "Size this request" }).click();
    await expect(page.getByRole("alert")).toBeVisible();
    await shot(page, "Plan-error");
  });

  /** A project with a sized request. */
  const sized = async (page: Page, mock = "") => {
    await open(page, "/p/pr0004/plan", mock);
    await page.getByRole("textbox", { name: /What do you want to build/ }).fill(request);
    await page.getByRole("button", { name: "Size this request" }).click();
  };

  test(`question screens${suffix}`, async ({ page }) => {
    await sized(page);
    await page.getByRole("button", { name: "Continue to questions" }).click();
    await expect(page.getByRole("button", { name: "Cancel" })).toBeVisible();
    await shot(page, "Plan-asking");
    await expect(page.getByRole("heading", { name: "Five questions before planning" })).toBeVisible();
    await shot(page, "PlanQuestions");
    await page.getByRole("radio", { name: "Any ISO 4217 code" }).click();
    await page.getByRole("radio", { name: "Admins only" }).click();
    await shot(page, "PlanQuestions-answered");

    await sized(page, "clear");
    await page.getByRole("button", { name: "Continue to questions" }).click();
    await expect(page.getByText(/Nothing is unclear/)).toBeVisible();
    await shot(page, "Plan-no-questions");
  });

  test(`document screens${suffix}`, async ({ page }) => {
    await sized(page);
    await page.getByRole("button", { name: "Continue to questions" }).click();
    await page.getByRole("button", { name: /Write the plan/ }).click();
    await expect(page.getByRole("button", { name: "Cancel" })).toBeVisible();
    await shot(page, "PlanDocs-writing");
    await expect(page.getByRole("heading", { name: "Multi-currency invoicing" })).toBeVisible();
    await shot(page, "PlanDocs-roadmap-next");
    await expect(page.getByText("Estimate")).toBeVisible();
    await shot(page, "PlanDocs");
    const tabs = page.getByRole("tablist", { name: "The plan" });
    await tabs.getByRole("tab", { name: "Roadmap" }).click();
    await page.getByText("3 tasks").click();
    await shot(page, "PlanDocs-roadmap");
    await tabs.getByRole("tab", { name: "PRD.md" }).click();
    await page.getByRole("button", { name: "Edit", exact: true }).click();
    const text = page.getByRole("textbox", { name: "PRD.md" });
    await text.fill((await text.inputValue()).replace("- Daily rates", "- Weekly rates"));
    await shot(page, "PlanDocs-edit");
    await page.getByRole("button", { name: "Save" }).click();
    await expect(page.getByRole("button", { name: "Write the roadmap again" })).toBeVisible();
    await page.getByRole("button", { name: "History" }).click();
    await expect(page.getByRole("region", { name: "Changes since version 1" })).toBeVisible();
    await shot(page, "PlanDocs-history");

    await page.getByRole("button", { name: "Write the roadmap again" }).click();
    await page.getByRole("button", { name: "Pause project" }).click();
    await page.getByRole("button", { name: "Approve only" }).click();
    await expect(page.getByText("BIL-49")).toBeVisible();
    await shot(page, "Plan-approved");
    await page.getByRole("button", { name: "Read the documents" }).click();
    await expect(page.getByRole("button", { name: "Back to the tasks" })).toBeVisible();
    await shot(page, "PlanDocs-approved");
    await page.getByRole("button", { name: "Back to the tasks" }).click();
    await page.getByRole("button", { name: "Plan another request" }).click();
    await shot(page, "Plan-next");
  });

  test(`task screens${suffix}`, async ({ page }) => {
    await sized(page);
    await page.getByRole("radio", { name: /Medium/ }).click();
    await expect(page.getByRole("button", { name: "Draft the tasks" })).toBeVisible();
    await shot(page, "Plan-medium");
    await page.getByRole("button", { name: "Draft the tasks" }).click();
    await expect(page.getByRole("button", { name: "Cancel" })).toBeVisible();
    await shot(page, "Plan-drafting");
    await expect(page.getByRole("button", { name: "Approve and start" })).toBeVisible();
    await shot(page, "PlanTasks");
  });

  /** A medium plan that was just approved and started. */
  const started = async (page: Page, mock = "") => {
    await sized(page, mock);
    await page.getByRole("radio", { name: /Medium/ }).click();
    await page.getByRole("button", { name: "Draft the tasks" }).click();
    await page.getByRole("button", { name: "Approve and start" }).click();
    await expect(page.getByText("gradlew").first()).toBeVisible();
    if (!mock) await shot(page, "Plan-trust");
    await page.getByRole("button", { name: "Trust and run" }).click();
    await expect(page.getByRole("heading", { name: "Work has started" })).toBeVisible();
  };

  test(`work goes on${suffix}`, async ({ page }) => {
    await started(page, "working");
    await expect(page.getByText(/changing Invoice.java/)).toBeVisible();
    await shot(page, "Plan-running");
    await page.getByRole("button", { name: "Pause project" }).click();
    await expect(page.getByText(/finishes first/)).toBeVisible();
    await shot(page, "Plan-pausing");
    await page.getByRole("button", { name: "Stop now" }).click();
    await expect(page.getByText("No task runs.")).toBeVisible();
    await shot(page, "Plan-paused");
  });

  test(`work needs a person${suffix}`, async ({ page }) => {
    await started(page, "human");
    await expect(page.getByText("BIL-49 needs you.")).toBeVisible({ timeout: 15_000 });
    await shot(page, "Plan-needs-human");
  });

  test(`work is done${suffix}`, async ({ page }) => {
    test.slow();
    await started(page);
    await expect(page.getByText("Done, in your folder").first()).toBeVisible({ timeout: 15_000 });
    await shot(page, "Plan-first-commit");
    await expect(page.getByRole("heading", { name: "All tasks are done" })).toBeVisible({ timeout: 30_000 });
    await shot(page, "Plan-done");
  });

  test(`a small request${suffix}`, async ({ page }) => {
    await sized(page);
    await page.getByRole("radio", { name: /Small/ }).click();
    await expect(page.getByRole("button", { name: "Run it now" })).toBeVisible();
    await shot(page, "Plan-one-task");
  });

  test(`git and what a request asks for${suffix}`, async ({ page }) => {
    await open(page, "/p/pr0004");
    const box = page.getByRole("textbox", { name: /What do you want to build/ });
    await box.fill("Fix the rounding and push it");
    await page.getByRole("button", { name: "Continue" }).click();
    await expect(page.getByRole("heading", { name: "A bug fix" })).toBeVisible();
    await shot(page, "Overview-understood");
    await box.fill("make it better");
    await page.getByRole("button", { name: "Continue" }).click();
    await expect(page.getByLabel("Your answer")).toBeVisible();
    await shot(page, "Overview-question");
    await page.evaluate(() => (window.location.hash = "/p/pr0004/code"));
    const git = page.getByRole("region", { name: "Git" });
    await git.getByRole("combobox").selectOption("main");
    await git.getByRole("button", { name: "Bring in main" }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Trust and run" }).click();
    await page.getByRole("button", { name: "Let Claude Code explain it" }).click();
    await expect(page.getByText("Both can be done one after the other.")).toBeVisible();
    await shot(page, "Code-merge");
    await page.getByRole("radio", { name: "Take what Claude Code suggests" }).click();
    await page.getByRole("radio", { name: /^Delete the file/ }).click();
    await page.getByRole("button", { name: "Try it with my checks" }).click();
    await expect(page.getByText("npm test, 3.1 s")).toBeVisible();
    await shot(page, "Code-merge-decided");
    await page.getByRole("button", { name: "Finish the merge" }).click();
    await page.getByRole("button", { name: "Merge it now" }).click();
    await expect(page.getByRole("button", { name: "Undo the merge" })).toBeVisible();
    await shot(page, "Code-merged");
  });

  test(`app screens${suffix}`, async ({ page }) => {
    await open(page, "/settings");
    await shot(page, "AppSettings");
    await open(page, "/setup");
    await expect(page.getByRole("button", { name: "Continue" })).toBeVisible();
    await shot(page, "Setup-ready");
    await page.getByRole("button", { name: "Continue" }).click();
    await shot(page, "SetupImport");
    await page.getByRole("button", { name: "Choose folder" }).click();
    await expect(page.getByLabel("Into the library of")).toBeVisible();
    await shot(page, "SetupImport-review");
    await open(page, "/debug");
    await shot(page, "Debug");
    await page.getByRole("button", { name: "Run a tiny test" }).click();
    await expect(page.getByText("Claude Code replied")).toBeVisible();
    await expect(page.getByRole("log")).toContainText("hello");
    await shot(page, "Debug-finished");
  });

  test(`empty, missing and error states${suffix}`, async ({ page }) => {
    await open(page, "/setup", "setup");
    await expect(page.getByText(/was not found/)).toBeVisible();
    await shot(page, "Setup");
    await open(page, "/debug", "setup");
    await shot(page, "Debug-offline");

    await open(page, "/workspaces", "empty");
    await expect(page.getByText(/Create one to begin/)).toBeVisible();
    await shot(page, "Workspaces-empty");
    await page.getByRole("button", { name: "Create a workspace" }).click();
    await page.getByLabel("Name").fill("Acme Platform");
    await page.keyboard.press("Enter");
    await page.getByRole("table").getByRole("link", { name: "Acme Platform" }).click();
    await expect(page.getByText(/no projects yet/)).toBeVisible();
    await shot(page, "EmptyHome");

    await open(page, "/workspaces", "error");
    await page.getByRole("table").getByRole("link", { name: "Acme Platform" }).click();
    await expect(page.getByRole("alert")).toBeVisible();
    await shot(page, "ErrorHome");
  });

  test(`research and settings${suffix}`, async ({ page }) => {
    await open(page, "/p/pr0004/overview");
    await page.getByRole("button", { name: /BIL-33/ }).click();
    await expect(page.getByRole("dialog").getByText("PostgreSQL").first()).toBeVisible();
    await shot(page, "Overview-research");
    await page.keyboard.press("Escape");
    await page.evaluate(() => (window.location.hash = "/p/pr0004/board?task=task-33"));
    await page.getByRole("tab", { name: "Result" }).click();
    await shot(page, "Drawer-result");
    await page.keyboard.press("Escape");
    await page.evaluate(() => (window.location.hash = "/p/pr0004/board?task=task-30"));
    await page.getByRole("tab", { name: "Verifier" }).click();
    await expect(page.getByText("Design review")).toBeVisible();
    await shot(page, "DrawerVerifier-design");
    await page.keyboard.press("Escape");
    await page.evaluate(() => (window.location.hash = "/p/pr0004/settings"));
    await expect(page.getByRole("button", { name: "Look on the web" })).toBeVisible();
    await shot(page, "ProjectSettings");
    await page.getByRole("button", { name: "Pictures for the design review" }).click();
    await page.getByLabel("Dev server command").fill("npm run dev");
    await page.getByLabel("Pages, one on each line").fill("/invoices\n/customers");
    await shot(page, "ProjectSettings-pictures");
  });

  test(`phase 16 screens${suffix}`, async ({ page }) => {
    await open(page, "/p/pr0004/roadmap");
    await expect(page.getByRole("region", { name: "Timeline" })).toBeVisible();
    await shot(page, "Roadmap");
    await page.getByRole("tab", { name: "Board" }).click();
    await page.getByRole("group", { name: "Views of Board" }).getByRole("button", { name: "Graph" }).click();
    await expect(page.getByRole("region", { name: "Task dependencies" })).toBeVisible();
    await shot(page, "Graph");
    await page.getByRole("tab", { name: "Settings" }).click();
    await expect(page.getByLabel("Build", { exact: true })).toBeVisible();
    await shot(page, "ProjectSettings-full");
    await page.getByLabel("Lint", { exact: true }).selectOption("own");
    await page.getByRole("button", { name: "Full autonomy" }).click();
    await page.locator("#main").evaluate((el) => el.scrollTo(0, el.scrollHeight));
    await shot(page, "ProjectSettings-end");
    await page.getByRole("tab", { name: "Usage" }).click();
    await page.getByRole("group", { name: "Views of Usage" }).getByRole("button", { name: "Reports" }).click();
    await expect(page.getByRole("table", { name: "What was done" })).toBeVisible();
    await shot(page, "ProjectReports");
    await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Reports" }).click();
    await expect(page.getByRole("table", { name: "What was done in each project" })).toBeVisible();
    await shot(page, "Reports");
    await page.getByRole("button", { name: /^Notifications/ }).click();
    await expect(page.getByRole("dialog", { name: "Notifications" })).toBeVisible();
    await shot(page, "Tray");
    await page.keyboard.press("Escape");
    await page.keyboard.press("Control+k");
    await expect(page.getByRole("option").first()).toBeVisible();
    await shot(page, "Palette");
  });
}
