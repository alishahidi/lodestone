import { clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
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


const list = async () => {
  const projects = await commands.projectList(WS);
  render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter><ChangeList workspaceId={WS} projects={projects} /></MemoryRouter>
    </QueryClientProvider>,
  );
};

it("says that the projects may not fit when a task was skipped and the others have the change (D85)", async () => {
  const change = await quickly(async () => {
    const c = await planned();
    const { parts } = await commands.changeApprove(c.id, c.version, null);
    await commands.taskSkip(parts[2]?.task?.id ?? "");
    await commands.changeStart(c.id);
    while (!(await commands.changeWork(c.id)).together);
    return c;
  });
  showIt(change);
  await button("Approve all");
  expect((await part("web-app")).textContent).toMatch(/skipped/i);
  expect(screen.queryByText(/May not fit together|Contract mismatch/)).toBeInTheDocument();
});

it("does not let the user approve a change that could not be shown", async () => {
  const change = await worked();
  vi.spyOn(commands, "taskDiff").mockRejectedValue({ code: "git", message: "The commit is gone.", details: null });
  const approve = vi.spyOn(commands, "changeApproveWork");
  showIt(change);
  await waitFor(() => expect(screen.getAllByText("Could not read the change")).toHaveLength(3), { timeout: 5000 });
  await click("Approve all");
  expect(approve).not.toHaveBeenCalled();
});

it("does not ask to approve what is approved already", async () => {
  const change = await worked();
  const { items } = await commands.changeWork(change.id);
  await commands.changeApproveWork(change.id, items.map(({ task }) => ({ project_id: task.project_id, commit: task.commit_sha ?? "" })));
  show(`/w/${WS}/changes/${change.id}?step=live`);
  await screen.findByText("Open the review");
  expect(screen.queryByText(/then approve it or roll it back/)).toBeNull();
});

it("does not say that tasks will start when all is approved", async () => {
  const change = await worked();
  const { items } = await commands.changeWork(change.id);
  await commands.changeApproveWork(change.id, items.map(({ task }) => ({ project_id: task.project_id, commit: task.commit_sha ?? "" })));
  show(`/w/${WS}/changes/${change.id}?step=plan`);
  await screen.findByText("What comes next");
  expect(screen.queryByText(/A task starts when those before it are done/)).toBeNull();
});

it("does not say that tasks start by themselves after 'Approve only'", async () => {
  const change = await planned();
  await commands.changeApprove(change.id, change.version, null);
  show(`/w/${WS}/changes/${change.id}?step=plan`);
  await screen.findByText("What comes next");
  expect(screen.queryByText(/A task starts when those before it are done/)).toBeNull();
});

it("does not show '0 of 3 done' as done on Home when every task was skipped", async () => {
  const change = await planned();
  const { parts } = await commands.changeApprove(change.id, change.version, null);
  for (const { task } of parts) if (task) await commands.taskSkip(task.id);
  await list();
  await userEvent.click(await screen.findByText("1 finished"));
  expect(screen.queryByText("0 of 3 done")).toBeNull();
});

it("forgets why it did not start once it went on another way", async () => {
  const change = await planned();
  await commands.changeApprove(change.id, change.version, null);
  const real = commands.changeStart;
  const start = vi.spyOn(commands, "changeStart").mockImplementation(async (id) => {
    await real(id);
    throw { code: "not_ready", message: "web-app did not start. Its folder is gone.", details: null };
  });
  showIt(change);
  await click("Start");
  expect(await screen.findByText(/web-app did not start/)).toBeVisible();
  expect(start).toHaveBeenCalledOnce();
  // Everything runs to its end after that.
  await screen.findByText(/^Nothing is left to do/, {}, { timeout: 25_000 });
  expect(screen.queryByText(/web-app did not start/)).toBeNull();
}, 30_000);

it("does not say that a task starts soon when its project works on something else and it was not started (D82)", async () => {
  const change = await planned();
  await commands.changeApprove(change.id, change.version, null);
  const lib = change.parts[0]?.project_id;
  const all = (await commands.projectList(WS)).map((s) => ({ ...s, project: { ...s.project, status: s.project.id === lib ? ("running" as const) : s.project.status, status_reason: null } }));
  vi.spyOn(commands, "projectList").mockResolvedValue(all);
  showIt(change);
  await button("Start");
  expect(screen.queryByText("It starts as soon as there is a place for it.")).toBeNull();
});

it("stand-in: starting one workspace task leaves the tasks of another one alone, as the backend does (D82)", async () => {
  const [a, b] = await quickly(async () => {
    const [first, second] = [await planned(), await planned(`${request} again`)];
    await commands.changeApprove(first.id, first.version, null);
    await commands.changeApprove(second.id, second.version, null);
    await commands.changeStart(first.id);
    while (!(await commands.changeWork(first.id)).together);
    // Long enough for another task.
    for (let i = 0; i < 100; i += 1) await new Promise((r) => setTimeout(r, 100));
    return [first, second];
  });
  expect((await commands.changeWork(a.id)).items.map((i) => i.task.status)).toEqual(["done", "done", "done"]);
  expect((await commands.changeWork(b.id)).items.map((i) => i.task.status)).toEqual(["todo", "todo", "todo"]);
}, 20_000);

it("says on Home when the workspace tasks can be old", async () => {
  await planned();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter><ChangeList workspaceId={WS} projects={[]} /></MemoryRouter>
    </QueryClientProvider>,
  );
  expect(await screen.findByText("awaiting approval")).toBeVisible();
  vi.spyOn(commands, "changeList").mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
  await client.invalidateQueries({ queryKey: ["changes"] });
  expect(await screen.findByText(/The database is locked/)).toBeVisible();
});
