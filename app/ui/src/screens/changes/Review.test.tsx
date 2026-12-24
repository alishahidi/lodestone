import { clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { commands, type ChangeSet } from "@/bindings";
import { installMockIpc } from "@/mock/ipc";
import { ChangeList } from "./ChangeList";
import { ChangeScreen } from "./ChangeScreen";

const WS = "ws0001";
const request = "Rename amount in billing-api, web-app and shared-lib";

beforeEach(() => installMockIpc());
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
  clearMocks();
});

const show = (route: string) =>
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <MemoryRouter initialEntries={[route]}>
        <main id="main" tabIndex={-1}>
          <Routes>
            <Route path="/w/:ws/changes/:change" element={<ChangeScreen />} />
          </Routes>
        </main>
      </MemoryRouter>
    </QueryClientProvider>,
  );
const showIt = ({ id }: ChangeSet) => show(`/w/${WS}/changes/${id}`);
const button = (name: string) => screen.findByRole("button", { name }, { timeout: 4000 });
const click = async (name: string) => userEvent.click(await button(name));

/** Lets the stand-in work without anybody waiting for it: its clock runs as fast as it can. */
async function quickly<T>(work: () => Promise<T>): Promise<T> {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  let isOver = false;
  const going = work().finally(() => (isOver = true));
  while (!isOver) await vi.advanceTimersByTimeAsync(100);
  vi.useRealTimers();
  return going;
}

/** Planned, and every project is trusted. */
const planned = async (text = request): Promise<ChangeSet> => {
  const projects = (await commands.projectList(WS)).map((s) => s.project);
  const names = ["shared-lib", "billing-api", "web-app"];
  const { id } = await commands.changeCreate(WS, text, names.map((n) => projects.find((p) => p.name === n)?.id ?? ""));
  const change = await commands.changePlan(id);
  for (const { project_id } of change.parts) await commands.projectTrust(project_id);
  return change;
};

/** All tasks are done and have a commit, and the projects were checked together. */
const worked = (text = request) =>
  quickly(async () => {
    const change = await planned(text);
    await commands.changeApprove(change.id, change.version, null);
    await commands.changeStart(change.id);
    while (!(await commands.changeWork(change.id)).together);
    return change;
  });
const part = (name: string) => screen.findByRole("region", { name }, { timeout: 4000 });

it("opens the review of finished work, and approves one project or the rest, with what comes next", async () => {
  const change = await worked();
  showIt(change);
  const lib = await part("shared-lib");
  expect(lib).toHaveTextContent("waiting for you");
  expect(await within(lib).findByText(/^Passed: .*Tests/)).toBeVisible();
  expect((await within(lib).findAllByRole("region", { name: /^Diff of / })).length).toBeGreaterThan(0);
  await button("Approve all");
  await click("Approve shared-lib");
  await waitFor(() => expect(lib).toHaveTextContent("approved"));
  expect(within(lib).queryByRole("button", { name: "Approve shared-lib" })).toBeNull();
  // The button is gone, and the keyboard is still at this project.
  await waitFor(() => expect(screen.getByRole("group", { name: "Decide about shared-lib" })).toHaveFocus());
  expect(screen.queryByText("What comes next")).toBeNull();
  await click("Approve the remaining 2");
  const next = await part("What comes next");
  expect(next).toHaveTextContent("in the folder of each project, not committed");
  expect(within(next).getByRole("link", { name: "Code of shared-lib" })).toHaveAttribute("href", `/p/${change.parts[0]?.project_id}/code`);
});

it("rolls one project back, says that the others may not fit, and undoes it", async () => {
  const change = await worked();
  const { parts } = (await commands.changeGet(change.id)).change;
  const from = parts[0]?.task;
  if (!from) throw new Error("shared-lib has no task");
  const message = { id: "m1", to_id: parts[2]?.project_id ?? "", from, text: "It is renamed.", sent_at: 1, readers: [], on_its_way: [] };
  vi.spyOn(commands, "messageList").mockResolvedValue([{ ...message, state: "waiting" }]);
  showIt(change);
  await click("Roll back web-app");
  const web = await part("web-app");
  await waitFor(() => expect(web).toHaveTextContent("You took it out of your folder again. Its work is kept, so you can put it back."));
  expect(screen.getByRole("alert")).toHaveTextContent("web-app does not have the change any more, but shared-lib, billing-api do. The next task in web-app is told what changed.");
  expect(await screen.findByText("Checking the projects together", {}, { timeout: 4000 })).toBeVisible();
  // What is checked must stay the same until the check is over.
  expect(await button("Undo rollback of web-app")).toHaveAttribute("aria-disabled", "true");
  await waitFor(async () => expect(await button("Undo rollback of web-app")).toHaveAttribute("aria-disabled", "false"), { timeout: 8000 });
  await click("Undo rollback of web-app");
  await waitFor(() => expect(web).toHaveTextContent("waiting for you"));
  expect(screen.queryByRole("alert")).toBeNull();
});

it("shows why a project cannot be rolled back, at that project", async () => {
  showIt(await worked(`${request} merged`));
  await click("Roll back billing-api");
  const billing = await part("billing-api");
  expect(await within(billing).findByRole("alert")).toHaveTextContent("You changed the same lines in your folder since.");
  expect(billing).toHaveTextContent("waiting for you");
});

it("approves nothing that is not on the screen", async () => {
  const change = await worked();
  const works = [{ project_id: change.parts[0]?.project_id ?? "", commit: "another" }];
  await expect(commands.changeApproveWork(change.id, works)).rejects.toMatchObject({ code: "invalid" });
});

it("has nothing to decide before all tasks are over, or without a commit", async () => {
  const change = await planned();
  const approved = await commands.changeApprove(change.id, change.version, null);
  const { unmount } = show(`/w/${WS}/changes/${change.id}?step=review`);
  expect(await screen.findByText(/You can decide when all tasks are over/)).toBeVisible();
  expect(screen.queryByRole("button", { name: /^Approve/ })).toBeNull();
  unmount();
  for (const { task } of approved.parts) if (task) await commands.taskAccept(task.id);
  showIt(change);
  expect(await screen.findByText("No project has changed files, so there is nothing to approve.")).toBeVisible();
});

it("tells Home what waits for a review, and how it ended", async () => {
  const change = await worked();
  const projects = await commands.projectList(WS);
  const list = () =>
    render(
      <QueryClientProvider client={new QueryClient()}>
        <MemoryRouter>
          <ChangeList workspaceId={WS} projects={projects} />
        </MemoryRouter>
      </QueryClientProvider>,
    );
  const first = list();
  expect(await screen.findByText("waiting for your review")).toBeVisible();
  first.unmount();
  const { parts } = (await commands.changeGet(change.id)).change;
  const { items } = await commands.changeWork(change.id);
  const works = items.map(({ task }) => ({ project_id: task.project_id, commit: task.commit_sha ?? "" }));
  expect(parts.filter((p) => p.verdict === "waiting")).toHaveLength(3);
  await commands.changeApproveWork(change.id, works.slice(0, 2));
  if (works[2]) await commands.changeRollBack(change.id, works[2]);
  list();
  await userEvent.click(await screen.findByText("1 finished"));
  expect(screen.getByText("2 of 3 approved")).toBeVisible();
});
