import { clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes, useNavigate } from "react-router";
import { Toaster, toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands, type ChangeSet } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { useBranches } from "@/stores/branches";
import { useChangeStore } from "@/stores/changes";
import { choose } from "@/test/pick";
import { ChangeList } from "./ChangeList";
import { ChangeScreen, NewChangeScreen } from "./ChangeScreen";

const WS = "ws0001";
const NEW = `/w/${WS}/changes/new`;

function Elsewhere() {
  const navigate = useNavigate();
  return <button onClick={() => navigate(-1)}>Elsewhere</button>;
}
function Away() {
  const navigate = useNavigate();
  return <button onClick={() => navigate("/away")}>Leave</button>;
}
const show = (route = NEW) => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[route]}>
        <Away />
        <main id="main" tabIndex={-1}>
          <Routes>
            <Route path="/w/:ws/changes/new" element={<NewChangeScreen />} />
            <Route path="/w/:ws/changes/:change" element={<ChangeScreen />} />
            <Route path="*" element={<Elsewhere />} />
          </Routes>
        </main>
      </MemoryRouter>
      <Toaster />
    </QueryClientProvider>,
  );
};
const button = (name: string | RegExp) => screen.findByRole("button", { name }, { timeout: 4000 });
const click = async (name: string | RegExp) => userEvent.click(await button(name));
const box = () => screen.findByLabelText<HTMLTextAreaElement>("What should change across your projects?");
const project = (name: string) => screen.findByRole("checkbox", { name: new RegExp(`^${name}`) });
const all = async () => (await commands.changeList(WS)).map((e) => e.change);
const request = "Rename amount in billing-api, web-app and shared-lib";

/** A change set that is planned, without the screen. */
const planned = async (text = request, names = ["shared-lib", "billing-api", "web-app", "docs-site"]): Promise<ChangeSet> => {
  const projects = (await commands.projectList(WS)).map((s) => s.project);
  const { id } = await commands.changeCreate(WS, text, names.map((n) => projects.find((p) => p.name === n)?.id ?? ""));
  return commands.changePlan(id);
};
const showIt = ({ id }: ChangeSet) => show(`/w/${WS}/changes/${id}`);

beforeEach(() => {
  installMockIpc();
  useChangeStore.setState({ drafts: {}, wishes: {}, runs: {}, open: null });
  useBranches.setState({ forAll: {} });
});
afterEach(() => {
  cleanup();
  toast.dismiss();
  vi.restoreAllMocks();
  clearMocks();
  window.history.replaceState(null, "", "/");
});

it("chooses projects from the request until the user decides, and plans them", async () => {
  show();
  expect(await button("Plan the workspace task")).toBeDisabled();
  await userEvent.type(await box(), "Rename amount in billing-api");
  for (const name of ["billing-api", "web-app", "shared-lib", "mobile", "infra"]) expect(await project(name)).toBeChecked();
  expect(await project("docs-site")).not.toBeChecked();
  expect(screen.getByText("billing-api is an API it calls")).toBeVisible();
  await userEvent.click(await project("infra"));
  await userEvent.click(await project("docs-site"));
  // What the user decided stays, and the rest follows the text.
  await userEvent.type(await box(), " and web-app and infra");
  expect(await project("infra")).not.toBeChecked();
  expect(await project("docs-site")).toBeChecked();
  expect(await project("mobile")).not.toBeChecked();

  await click("Plan the workspace task");
  expect(await screen.findByText("Claude Code looks into 3 projects")).toBeVisible();
  expect(await screen.findByText(/reading invoice\.ts/)).toBeVisible();
  const steps = await screen.findByRole("list", { name: "What each project does" }, { timeout: 4000 });
  expect(within(steps).getAllByRole("listitem", { hidden: false }).length).toBeGreaterThan(1);
  expect(useChangeStore.getState().drafts).toEqual({ [`new-${WS}`]: undefined });
  expect((await all())[0]?.parts).toHaveLength(3);
});

it("shows the order, the contract and what stays, and approves what was seen", async () => {
  showIt(await planned());
  expect(await screen.findByRole("heading", { name: "Rename amount to amountMinor" })).toBeVisible();
  const list = screen.getByRole("list", { name: "What each project does" });
  expect(list).toHaveTextContent(/shared-lib.*Runs first.*billing-api.*After shared-lib.*web-app.*After shared-lib, billing-api/);
  expect(screen.getByRole("region", { name: "What the projects agree on" })).toHaveTextContent("GET /invoices stays as it is");
  expect(screen.getByRole("region", { name: /^Stay as they are/ })).toHaveTextContent("docs-siteIt does not use the field.");
  const before = screen.getByRole("region", { name: "Before you start" });
  await waitFor(() => expect(before).toHaveTextContent("Estimateabout 240k tokens"));
  expect(before).toHaveTextContent("Left today560k");

  const approve = vi.spyOn(commands, "changeApprove");
  const start = vi.spyOn(commands, "changeStart");
  await userEvent.dblClick(await button("Approve only"));
  expect(await screen.findByText(/Start them all together here/)).toBeVisible();
  expect([approve.mock.calls.length, start.mock.calls.length]).toEqual([1, 0]);
  const [change] = await all();
  await userEvent.click(screen.getByRole("link", { name: "Plan" }));
  expect(await screen.findByRole("region", { name: "What comes next" })).toHaveTextContent("Nothing works on them until you start them.");
  const key = change?.parts[1]?.task?.key ?? "";
  expect(screen.getByRole("link", { name: key })).toHaveAttribute("href", expect.stringMatching(/^\/p\/.+\/board\?task=/));
  expect(screen.queryByRole("button", { name: /Delete|Approve|Back$/ })).toBeNull();
  // The drawer of a task knows what it waits for in other projects.
  const detail = await commands.taskDetail(change?.parts[1]?.task?.id ?? "");
  expect([detail.needs_elsewhere.length, detail.blocks_elsewhere.length]).toEqual([1, 1]);
});

it("is approved for a new branch in all its projects", async () => {
  const change = await planned();
  showIt(change);
  const where = await screen.findByRole("list", { name: "The branch in each project" });
  expect(where).toHaveTextContent("shared-lib: feat/login");
  await choose(screen.getByRole("combobox", { name: "Work on" }), "A new branch");
  const name = screen.getByRole("textbox", { name: "Name of the branch" });
  expect(name).toHaveValue("feat/rename-amount-in-billing-api");
  await userEvent.clear(name);
  expect(await button("Approve only")).toHaveAttribute("aria-disabled", "true");
  await userEvent.type(name, "feat/amount");
  expect(where).toHaveTextContent("web-app: new, from main");
  const approve = vi.spyOn(commands, "changeApprove");
  await click("Approve only");
  const trust = async () => {
    for (;;) {
      const dialog = screen.queryByRole("dialog");
      const yes = dialog && within(dialog).queryByRole("button", { name: /^Trust/ });
      if (!yes) return;
      await userEvent.click(yes);
    }
  };
  await trust();
  await waitFor(() => expect(approve).toHaveBeenCalledWith(change.id, change.version, "feat/amount"));
  await waitFor(async () => expect((await commands.changeWork(change.id)).branch).toBe("feat/amount"));
});

it("says why nothing was approved, and shows the plan as it is now", async () => {
  const change = await planned();
  showIt(change);
  await button("Approve only");
  await commands.changePlan(change.id);
  await click("Approve only");
  expect(await screen.findByRole("alert")).toHaveTextContent("Nothing was approved. This plan has changed since you read it.");
  await click("Approve only");
  expect(await button("Start")).toBeVisible();
});

it("warns before a plan that is too much, and says in which project", async () => {
  const change = await planned();
  const billing = change.parts[1]?.project_id ?? "";
  await commands.budgetSetLimit("daily", null, 1_600_000);
  await commands.budgetSetLimit("task", billing, 110_000);
  showIt(change);
  expect(await screen.findByText("Close to today's budget")).toBeVisible();
  expect(screen.getByText("Close to the budget for one task in billing-api")).toBeVisible();
  expect(await button("Approve and start")).toBeEnabled();
});

it("goes back to the request, and plans it again only when the user wants that", async () => {
  showIt(await planned());
  await click("Back");
  expect(await box()).toHaveValue(request);
  expect(await project("docs-site")).toBeChecked();
  expect(await project("mobile")).not.toBeChecked();
  await click("Back to the plan");
  await click("Back");
  await userEvent.click(await project("docs-site"));
  expect(screen.getByText(/A new plan takes the place of this one/)).toBeVisible();
  await click("Plan it again");
  expect(await button("Approve and start")).toBeVisible();
  expect(screen.queryByText("docs-site")).toBeNull();
});

it("can be stopped, and nothing is lost", async () => {
  window.history.replaceState(null, "", "/?mock=wait");
  installMockIpc();
  show();
  await userEvent.type(await box(), request);
  await click("Plan the workspace task");
  await click("Stop");
  expect(await screen.findByText("You stopped it. Nothing was planned.")).toBeVisible();
  expect(await box()).toHaveValue(request);
  expect(screen.queryByRole("alert")).toBeNull();
  expect(document.activeElement).not.toBe(document.body);
});

it("says why it could not be planned, also after a restart, and tries again", async () => {
  show();
  await userEvent.type(await box(), "broken web-app");
  await click("Plan the workspace task");
  expect(await screen.findByRole("alert", {}, { timeout: 4000 })).toHaveTextContent("Could not plan itClaude Code is not signed in.");
  const [change] = await all();
  cleanup();
  if (change) showIt(change);
  expect(await screen.findByRole("alert")).toHaveTextContent("Claude Code is not signed in.");
  await click("Plan the workspace task");
  expect(await button("Approve only")).toBeVisible();
});

it("says honestly that nothing has to change", async () => {
  showIt(await planned("nothing to do", ["billing-api"]));
  expect(await screen.findByText(/found nothing that has to change/)).toBeVisible();
  expect(screen.queryByRole("button", { name: /^Approve/ })).toBeNull();
  await click("Delete");
  await click("Delete it now");
  await button("Elsewhere");
  expect(await all()).toEqual([]);
});

it("goes on when the user leaves, and keeps what is written", async () => {
  show();
  await userEvent.type(await box(), request);
  await click("Leave");
  await click("Elsewhere");
  expect(await box()).toHaveValue(request);
  await click("Plan the workspace task");
  await screen.findByText(/looks into 3 projects/);
  await click("Leave");
  expect(await screen.findByText("Rename amount to amountMinor: the plan waits for you on the Overview.", {}, { timeout: 4000 })).toBeVisible();
});

it("keeps what is written when it cannot be saved", async () => {
  vi.spyOn(commands, "changeCreate").mockRejectedValue({ code: "storage", message: "The disk is full." });
  show();
  await userEvent.type(await box(), request);
  await click("Plan the workspace task");
  expect(await screen.findByRole("alert")).toHaveTextContent("The disk is full.");
  expect(await box()).toHaveValue(request);
});

it("says when it cannot be loaded or is gone", async () => {
  show(`/w/${WS}/changes/none`);
  expect(await screen.findByRole("alert")).toHaveTextContent("That change set no longer exists.");
  expect(screen.getByRole("link", { name: "Back to the overview" })).toHaveAttribute("href", `/w/${WS}/overview`);
});

it("plans nothing without Claude Code", async () => {
  window.history.replaceState(null, "", "/?mock=setup");
  installMockIpc();
  show();
  await userEvent.type(await box(), request);
  await waitFor(async () => expect(await button("Plan the workspace task")).toHaveAccessibleDescription("Claude Code is not found"));
  expect(await button("Plan the workspace task")).toBeDisabled();
});

it("lists the change sets on Home, with the finished ones folded together", async () => {
  const change = await planned();
  const projects = await commands.projectList(WS);
  const list = () =>
    render(
      <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
        <MemoryRouter>
          <ChangeList workspaceId={WS} projects={projects} />
        </MemoryRouter>
      </QueryClientProvider>,
    );
  list();
  const row = await screen.findByRole("link", { name: /^Rename amount to amountMinor/ });
  expect(row).toHaveTextContent("shared-lib, billing-api, web-appawaiting approval");
  expect(row).toHaveAttribute("href", `/w/${WS}/changes/${change.id}`);
  cleanup();
  const approved = await commands.changeApprove(change.id, change.version, null);
  for (const { task } of approved.parts) if (task) await commands.taskSkip(task.id);
  list();
  expect(await screen.findByText("1 finished")).toBeVisible();
  cleanup();
  vi.spyOn(commands, "changeList").mockRejectedValue({ code: "storage", message: "The database is locked." });
  list();
  expect(await screen.findByRole("alert")).toHaveTextContent("The database is locked.");
});

/** The projects of a change set, trusted, so that nothing has to be asked. */
const trusted = async (change: ChangeSet) => {
  for (const { project_id, plan } of change.parts) if (plan) await commands.projectTrust(project_id);
  return change;
};
const pane = (key: RegExp) => screen.findByRole("article", { name: key });

it("asks for trust in each project, then approves and starts them in their order", async () => {
  window.history.replaceState(null, "", "/?mock=working");
  installMockIpc();
  const approve = vi.spyOn(commands, "changeApprove");
  showIt(await planned());
  await click("Approve and start");
  for (const name of ["shared-lib", "billing-api"]) {
    const dialog = await screen.findByRole("dialog", { name: `Do you trust ${name}?` });
    expect(approve).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Trust" }));
  }
  const last = await screen.findByRole("dialog", { name: "Do you trust web-app?" });
  await userEvent.click(within(last).getByRole("button", { name: "Trust and run" }));
  expect(await pane(/^SHA-\d+ live/)).toHaveTextContent("shared-lib");
  await waitFor(async () => expect(await pane(/^SHA-/)).toHaveTextContent("in progress"));
  expect(await pane(/^BIL-/)).toHaveTextContent(/Waits for SHA-\d+ in shared-lib\./);
  expect(await pane(/^WEB-/)).toHaveTextContent(/Waits for SHA-\d+ in shared-lib and BIL-\d+ in billing-api\./);
  // Only the one that runs can be steered.
  expect(screen.getAllByRole("textbox")).toHaveLength(1);
  expect(within(await pane(/^BIL-/)).queryByRole("button")).toBeNull();
  await waitFor(() => expect(screen.queryByRole("button", { name: /^(Start|Go on)$/ })).toBeNull());
  expect(approve).toHaveBeenCalledTimes(1);
});

it("starts nothing when one project is not trusted", async () => {
  const start = vi.spyOn(commands, "changeStart");
  const change = await planned();
  await commands.changeApprove(change.id, change.version, null);
  showIt(change);
  await click("Start");
  await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Not now" }));
  expect(start).not.toHaveBeenCalled();
  expect(await button("Start")).toBeEnabled();
});

it("shows what is done, what was skipped, what needs the user and what goes on", async () => {
  const change = await trusted(await planned());
  const approved = await commands.changeApprove(change.id, change.version, null);
  const [lib, billing] = approved.parts.map((p) => p.task?.id ?? "");
  await commands.taskAccept(lib ?? "");
  const original = commands.changeWork;
  vi.spyOn(commands, "changeWork").mockImplementation(async (id) => {
    const real = await original(id);
    real.items.forEach(({ task }) => task.id === billing && Object.assign(task, { status: "needs_human", status_reason: "Tests failed." }));
    return real;
  });
  showIt(change);
  expect(await pane(/^SHA-/)).toHaveTextContent("You marked it as done.");
  const stuck = await pane(/^BIL-/);
  expect(stuck).toHaveTextContent("Tests failed.");
  expect(within(stuck).getByRole("link", { name: /^Decide what to do with BIL-/ })).toHaveAttribute("href", expect.stringContaining("/board?task="));
  expect(screen.getByRole("status")).toHaveTextContent("A task needs you.");
  await commands.taskSkip(billing ?? "");
  expect(await pane(/^WEB-/)).toHaveTextContent("Waits for BIL-");
});

it("says why it did not start, and can be tried again", async () => {
  const change = await trusted(await planned());
  await commands.changeApprove(change.id, change.version, null);
  vi.spyOn(commands, "changeStart").mockRejectedValueOnce({ code: "invalid", message: "shared-lib did not start. Its folder is gone." });
  showIt(change);
  await click("Start");
  expect(await screen.findByRole("alert")).toHaveTextContent("shared-lib did not start. Its folder is gone.");
  await click("Start");
  await waitFor(async () => expect(await pane(/^SHA-/)).toHaveTextContent("in progress"));
  expect(screen.queryByRole("alert")).toBeNull();
});

/** A change set whose tasks are all over: done by Lodestone, by the user, or skipped. */
const finished = async (text = request, names?: string[]) => {
  const change = await trusted(await planned(text, names));
  const approved = await commands.changeApprove(change.id, change.version, null);
  const original = commands.changeWork;
  const ids = approved.parts.flatMap((p) => p.task?.id ?? []);
  for (const id of ids.slice(1)) await commands.taskSkip(id);
  await commands.changeStart(change.id);
  await waitFor(async () => expect((await original(change.id)).items[0]?.task.status).toBe("done"), { timeout: 5000 });
  return change;
};

it("checks the projects together when the last task is over, and says what was run", async () => {
  showIt(await finished());
  expect(await screen.findByText("Checking the projects together")).toBeVisible();
  expect(await screen.findByText("Verified together: the contract tests passed", {}, { timeout: 4000 })).toBeVisible();
  expect(screen.getByText("Verified per project")).toBeVisible();
  await userEvent.click(screen.getByText("What was run"));
  expect(screen.getByText(/^npm run test:contract, 4\.2 s$/)).toBeVisible();
  await click("Check again");
  expect(await screen.findByText("Checking the projects together")).toBeVisible();
}, 15_000);

it("shows why projects do not fit together, and never claims what nobody checked", async () => {
  showIt(await finished(`${request} mismatch`));
  expect(await screen.findByText("The projects do not fit together", {}, { timeout: 4000 })).toBeVisible();
  expect(screen.getByRole("region", { name: "Output of Contract tests" })).toHaveTextContent("lines have amountMinor FAILED");
  cleanup();
  showIt(await finished(request, ["shared-lib", "billing-api"]));
  expect(await screen.findByText("Not verified together: no project has contract tests", {}, { timeout: 4000 })).toBeVisible();
}, 20_000);

it("says which task nobody verified", async () => {
  const change = await trusted(await planned());
  const approved = await commands.changeApprove(change.id, change.version, null);
  for (const { task } of approved.parts) if (task) await commands.taskAccept(task.id);
  showIt(change);
  expect(await screen.findByText(/^You marked SHA-\d+, BIL-\d+, WEB-\d+ as done, so they were not verified$/)).toBeVisible();
  // Nothing was committed, so there is nothing to check together.
  expect(screen.queryByRole("button", { name: /^Check/ })).toBeNull();
});

it("changes the plan with what the user writes about it, and shows what was said", async () => {
  const change = await planned();
  showIt(change);
  const wish = async () => screen.findByLabelText("What should be different? You can also ask something.", {}, { timeout: 4000 });
  expect(await button("Send")).toBeDisabled();
  await userEvent.type(await wish(), "Make the first task smaller");
  await click("Send");
  expect(await screen.findByText(/^You can go on with something else/)).toBeVisible();
  const said = await screen.findByRole("list", { name: "What was said about this plan" }, { timeout: 4000 });
  expect(said).toHaveTextContent(/Make the first task smaller.*The first task is smaller now/);
  expect(screen.getByRole("list", { name: "What each project does" })).toHaveTextContent("InvoiceLine type, smaller");
  expect(await wish()).toHaveValue("");
  expect((await all())[0]?.state).toBe("planned");
});

it("keeps what was written about a plan when it did not work", async () => {
  const change = await planned();
  vi.spyOn(commands, "changeRevise").mockRejectedValue({ code: "run_failed", message: "No connection." });
  showIt(change);
  await userEvent.type(await screen.findByLabelText(/^What should be different/), "Smaller");
  await click("Send");
  expect(await screen.findByText("No connection.")).toBeVisible();
  expect(await screen.findByLabelText(/^What should be different/)).toHaveValue("Smaller");
  expect(screen.getByRole("list", { name: "What each project does" })).toHaveTextContent("Rename the field");
});

it("changes the task of one project by hand", async () => {
  showIt(await planned());
  await click("Edit the task for billing-api");
  const title = await screen.findByLabelText("Title");
  await userEvent.clear(title);
  await click("Save the task");
  expect(await screen.findByText(/the title is missing/)).toBeVisible();
  await userEvent.type(title, "Return minor units");
  await click("Save the task");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  const list = screen.getByRole("list", { name: "What each project does" });
  expect(list).toHaveTextContent("Return minor units");
  expect(list).toHaveTextContent("Read amountMinor in the invoice table and forms");
});
