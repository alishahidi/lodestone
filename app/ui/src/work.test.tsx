// What the screens do while the work goes on meanwhile.
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter, Route, Routes } from "react-router";
import type { ReactElement } from "react";
import { beforeEach, expect, it, vi } from "vitest";
import type { Task } from "@/bindings";
import { aProject, aRun, aSummary, aTask, aWorkspace, missing } from "@/test/data";
import { Board } from "@/screens/board/BoardScreen";
import { LiveScreen } from "@/screens/live/LiveScreen";
import { OverviewScreen } from "@/screens/OverviewScreen";
import { TaskDrawer } from "@/screens/project/task/TaskDrawer";
import { ApprovedStep } from "@/screens/project/plan/ApprovedStep";
import { SortableList } from "@/components/SortableList";
import { useFollowWork } from "@/queries/hooks";
import { qk } from "@/queries/keys";
import { useTaskRuns } from "@/stores/tasks";

const h = vi.hoisted(() => {
  const listeners: Record<string, (e: { payload: unknown }) => void> = {};
  const fns: Record<string, ReturnType<typeof vi.fn>> = {};
  const commands = new Proxy(fns, { get: (t, k: string) => (t[k] ??= vi.fn()) });
  const ev = (n: string) => ({ listen: (f: (e: { payload: unknown }) => void) => { listeners[n] = f; return Promise.resolve(() => {}); } });
  return { listeners, commands, events: { workChanged: ev("work"), taskProgress: ev("progress"), planProgress: ev("plan") }, toast: { error: vi.fn(), success: vi.fn() } };
});
vi.mock("sonner", () => ({ toast: h.toast }));
vi.mock("@/bindings", () => ({ commands: h.commands, events: h.events, tauriEvents: { dragEnter: { listen: () => Promise.resolve(() => undefined) }, dragLeave: { listen: () => Promise.resolve(() => undefined) }, dragDrop: { listen: () => Promise.resolve(() => undefined) } } }));
const c = h.commands as unknown as Record<string, ReturnType<typeof vi.fn>>;
const boom = { code: "storage", message: "database is locked", details: null };

let client: QueryClient;
const show = (ui: ReactElement, route = "/", path = "/") =>
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[route]}><Routes><Route path={path} element={ui} /></Routes></MemoryRouter>
    </QueryClientProvider>,
  );
const detail = (task: Task, ...runs: unknown[]) => ({ task, runs, branch: "lodestone/x", max_attempts: 2, tokens: 0, over_estimate: false, asks: [], messages: [], pausing: false });
const page = (text: string) => ({ lines: [{ kind: "said", parent: null, text }], next: 10, cut: false, more: false });

beforeEach(() => {
  vi.clearAllMocks();
  Object.values(c).forEach((f) => f.mockReset());
  useTaskRuns.setState({ runs: {} });
  client = new QueryClient({ defaultOptions: { queries: { retry: false }, mutations: { retry: false } } });
  c.healthCheck!.mockResolvedValue(missing);
  c.taskDiff!.mockResolvedValue(null);
  c.runLog!.mockResolvedValue(page("I begin."));
});

it("Home does not say nothing runs while a task runs (project was paused, its task finishes)", async () => {
  const p = aProject("p1", "w1", "billing-api", "paused");
  c.workspaceGet!.mockResolvedValue(aWorkspace("w1", "Acme"));
  c.projectList!.mockResolvedValue([aSummary(p)]);
  c.workNow!.mockResolvedValue({ running: [{ task: aTask(1, { status: "in_progress" }), project: "billing-api", run: null, reviews: [], unread: [], pausing: false }], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], asks: [] });
  show(<OverviewScreen />, "/w/w1", "/w/:ws");
  await screen.findByText("BIL-1");
  expect(screen.queryByText("Nothing running")).toBeNull();
});

it("a retry whose start failed can be tried again (the backend takes a task that is ready already)", async () => {
  let task = aTask(1, { status: "needs_human", attempts: 2 });
  c.taskDetail!.mockResolvedValue(detail(task));
  c.taskRetry!.mockImplementation(async () => {
    if (!["needs_human", "failed", "blocked", "ready"].includes(task.status)) throw { code: "invalid", message: `BIL-1 cannot be tried again: it is ${task.status}.`, details: null };
    task = { ...task, status: "ready" };
    return task;
  });
  c.projectGoOn!.mockRejectedValueOnce({ code: "claude_missing", message: "Claude Code was not found.", details: null }).mockResolvedValue(aProject("p1", "w1", "b", "running"));
  show(<TaskDrawer task={task} all={[task]} onClose={() => {}} />);
  await userEvent.click(await screen.findByRole("button", { name: /Say something and try again/ }));
  await userEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("not found");
  // Claude Code is back
  await userEvent.click(screen.getByRole("button", { name: "Try again" }));
  await waitFor(() => expect(c.taskRetry).toHaveBeenCalledTimes(2));
  await waitFor(() => expect(screen.queryByRole("alert")?.textContent ?? "").not.toMatch(/cannot be tried again/));
  await waitFor(() => expect(c.projectGoOn).toHaveBeenCalledTimes(2));
});

it("what the user typed survives one failed refresh of the board", async () => {
  const task = aTask(1, { status: "needs_human" });
  c.taskBoard!.mockResolvedValue({ over_estimate: [], milestones: [], tasks: [task] });
  c.taskDetail!.mockResolvedValue(detail(task));
  show(<Board project={aProject("p1", "w1", "b")} />, "/?task=t1");
  await userEvent.click(await screen.findByRole("button", { name: /Say something and try again/ }));
  await userEvent.type(screen.getByRole("textbox"), "Round half up.");
  c.taskBoard!.mockRejectedValueOnce(boom);
  await act(() => client.invalidateQueries({ queryKey: ["board", "p1"] }));
  await act(() => new Promise((r) => setTimeout(r, 50)));
  await act(() => client.invalidateQueries({ queryKey: ["board", "p1"] }));
  await act(() => new Promise((r) => setTimeout(r, 50)));
  expect(screen.queryByRole("textbox")).not.toBeNull();
  expect(screen.getByRole("textbox")).toHaveValue("Round half up.");
});

it("the review shows in an open drawer when it starts", async () => {
  const task = aTask(1, { status: "verifying" });
  const work = aRun("r1");
  c.taskDetail!.mockResolvedValue(detail(task, work));
  const Follow = () => (useFollowWork(), <TaskDrawer task={task} all={[task]} onClose={() => {}} />);
  show(<Follow />);
  const say = (activity: unknown) => act(async () => h.listeners.progress!({ payload: { project_id: "p1", task_id: "t1", attempt: 1, step: "checking", activity } }));
  await say(null);
  await screen.findByText(/^Work, started/);
  // tests are done; the review run is created, then Started and Doing are sent, all in step "checking" (run.rs:check)
  c.taskDetail!.mockResolvedValue(detail(task, work, aRun("r2", { kind: "verify", exit_status: "running", ended_at: null })));
  await say({ kind: "thinking" });
  await say({ kind: "reading", file: "Rate.java" });
  await screen.findByText(/^Review, started/, {}, { timeout: 4000 });
}, 8000);

it("Live does not show the log of the last try while a new one is prepared", async () => {
  const task = aTask(1, { status: "in_progress" });
  useTaskRuns.getState().setProgress("t1", { attempt: 1, step: "preparing", activity: null });
  c.workNow!.mockResolvedValue({ running: [{ task, project: "b", run: aRun("old", { kind: "verify", model: "haiku" }), reviews: [], unread: [], pausing: false }], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], asks: [] });
  c.runLog!.mockResolvedValue(page("The change does not meet criterion 2."));
  show(<LiveScreen />, "/w/w1/live", "/w/:ws/live");
  await screen.findByText(/preparing/);
  await new Promise((r) => setTimeout(r, 100));
  expect(screen.queryByText("The change does not meet criterion 2.") ?? screen.queryByText("haiku")).toBeNull();
});

it("Live does not say that nothing was said while the log loads", async () => {
  c.workNow!.mockResolvedValue({ running: [{ task: aTask(1, { status: "in_progress" }), project: "b", run: aRun("r1", { exit_status: "running" }), reviews: [], unread: [], pausing: false }], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], asks: [] });
  c.runLog!.mockReturnValue(new Promise(() => {}));
  show(<LiveScreen />, "/w/w1/live", "/w/:ws/live");
  await screen.findByText("BIL-1");
  expect(screen.queryByText(/has not said anything yet/)).toBeNull();
});

it("Live keeps its panes when one of the 3-second reads fails", async () => {
  c.workNow!.mockResolvedValue({ running: [{ task: aTask(1, { status: "in_progress" }), project: "b", run: aRun("r1", { exit_status: "running" }), reviews: [], unread: [], pausing: false }], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], asks: [] });
  show(<LiveScreen />, "/w/w1/live", "/w/:ws/live");
  await screen.findByText("BIL-1");
  c.workNow!.mockRejectedValueOnce(boom);
  await act(() => client.refetchQueries({ queryKey: ["work-now"] }));
  await act(async () => {});
  expect(screen.queryByText("BIL-1")).not.toBeNull();
});

it("a skipped task does not promise a commit", async () => {
  const task = aTask(1, { status: "skipped" });
  c.taskDetail!.mockResolvedValue(detail(task));
  show(<TaskDrawer task={task} all={[task]} onClose={() => {}} />);
  await screen.findByText("lodestone/x");
  expect(screen.queryByText("after verification")).toBeNull();
});

it("two quick moves, the first cannot be saved: the message is true", async () => {
  let saved = ["t1", "t2", "t3"];
  const get = () => ({ over_estimate: [], milestones: [], tasks: saved.map((id) => aTask(Number(id[1]), { milestone_id: null })) });
  c.taskBoard!.mockImplementation(async () => get());
  let n = 0;
  c.taskReorder!.mockImplementation(async (_p: string, ids: string[]) => {
    await new Promise((r) => setTimeout(r, 30));
    n += 1;
    if (n === 1) throw boom;
    saved = ids;
    return null;
  });
  show(<Board project={aProject("p1", "w1", "b")} />);
  const col = await screen.findByRole("region", { name: "To do" });
  const link = (k: string) => within(col).getByRole("link", { name: new RegExp(k) });
  fireEvent.keyDown(link("BIL-1"), { key: "ArrowDown", altKey: true });
  await waitFor(() => expect(within(col).getAllByText(/^BIL-/)[0]).toHaveTextContent("BIL-2"));
  fireEvent.keyDown(link("BIL-3"), { key: "ArrowUp", altKey: true });
  await waitFor(() => expect(n).toBeGreaterThanOrEqual(2));
  await new Promise((r) => setTimeout(r, 100));
  // it said the first move was not saved; is it?
  expect(h.toast.error.mock.calls.length > 0 && saved.indexOf("t2") < saved.indexOf("t1")).toBe(false);
});

it("a plan with every task skipped does not send the user to commits", async () => {
  c.planApproved!.mockResolvedValue([{ milestone: { id: "m1", title: "M", branch: "lodestone/x" }, tasks: [aTask(1, { status: "skipped" })] }]);
  show(<ApprovedStep project={aProject("p1", "w1", "b", "completed")} draft={{ size: "small" } as never} />);
  await screen.findByText("BIL-1");
  expect(screen.queryByText(/Look at the commits/)).toBeNull();
});

it("rows go back when the dragged one leaves the list", async () => {
  Element.prototype.setPointerCapture = () => {};
  const list = (items: string[]) => (
    <SortableList items={items} label="L" getId={(s) => s} getName={(s) => s} onMove={() => undefined} renderItem={(s) => <button>{s}</button>} />
  );
  const { rerender } = render(list(["a", "b", "c"]));
  const li = () => screen.getAllByRole("listitem");
  fireEvent.pointerDown(li()[0]!, { button: 0, clientY: 0, pointerId: 1 });
  fireEvent.pointerMove(li()[0]!, { clientY: 60, buttons: 1, pointerId: 1 });
  rerender(list(["b", "c"])); // the scheduler made "a" ready
  fireEvent.pointerUp(document.body, { pointerId: 1 });
  expect(li().map((x) => x.style.transform)).toEqual(["", ""]);
});

it("reads again what runs, the drawer and the board when the work changes", async () => {
  const task = aTask(1, { status: "ready" });
  c.workNow!.mockResolvedValue({ running: [], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], asks: [] });
  c.taskBoard!.mockResolvedValue({ over_estimate: [], milestones: [], tasks: [task] });
  c.taskDetail!.mockResolvedValue(detail(task));
  const Follow = () => (useFollowWork(), <><LiveScreen /><Board project={aProject("p1", "w1", "b")} /></>);
  show(<Follow />, "/w/w1/live?task=t1", "/w/:ws/live");
  await screen.findByRole("dialog");
  await screen.findByText("Nothing runs");
  const working = aTask(1, { status: "in_progress" });
  c.taskBoard!.mockResolvedValue({ over_estimate: [], milestones: [], tasks: [working] });
  c.taskDetail!.mockResolvedValue(detail(working, aRun("r1", { exit_status: "running", ended_at: null })));
  c.workNow!.mockResolvedValue({ running: [{ task: working, project: "b", run: null, reviews: [], unread: [], pausing: false }], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], asks: [] });
  await act(async () => h.listeners.work!({ payload: { project_id: "p1" } }));
  await screen.findByText("1 task in 1 project");
  await screen.findByText(/^Work, started/);
});

it("reads the tokens, the log and the change of a running task again by itself, and keeps the older lines", async () => {
  const task = aTask(1, { status: "in_progress" });
  const run = aRun("r1", { exit_status: "running", ended_at: null });
  c.workNow!.mockResolvedValue({ running: [{ task, project: "b", run, reviews: [], unread: [], pausing: false }], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], asks: [] });
  c.taskDetail!.mockResolvedValue(detail(task, run));
  c.runLog!.mockImplementation(async (_id: string, from: number | null) => page(from === null ? "I begin." : "I go on."));
  show(<><LiveScreen /><TaskDrawer task={task} all={[task]} onClose={() => {}} /></>, "/w/w1/live", "/w/:ws/live");
  await userEvent.click(await screen.findByRole("tab", { name: "Changes" }));
  await waitFor(() => expect(c.runLog!.mock.calls.filter(([, from]) => from === 10).length).toBeGreaterThan(3), { timeout: 6000 });
  expect(client.getQueryData<{ lines: unknown[] }>(qk.runLog("t1", "r1"))?.lines.length).toBeGreaterThan(1);
  await waitFor(() => expect(c.workNow!.mock.calls.length).toBeGreaterThan(1), { timeout: 5000 });
  await waitFor(() => expect(c.taskDiff!.mock.calls.length).toBeGreaterThan(1), { timeout: 5000 });
}, 15_000);

it("keeps a move that is still waiting to be saved", async () => {
  let saved = ["t1", "t2", "t3"];
  c.taskBoard!.mockImplementation(async () => ({ over_estimate: [], milestones: [], tasks: saved.map((id) => aTask(Number(id[1]), { milestone_id: null })) }));
  const waiting: (() => void)[] = [];
  c.taskReorder!.mockImplementation((_p: string, ids: string[]) => new Promise((done) => waiting.push(() => ((saved = ids), done(null)))));
  show(<Board project={aProject("p1", "w1", "b")} />);
  const col = await screen.findByRole("region", { name: "To do" });
  const down = () => fireEvent.keyDown(within(col).getByRole("link", { name: /BIL-1/ }), { key: "ArrowDown", altKey: true });
  const keys = () => within(col).getAllByText(/^BIL-\d+$/).map((k) => k.textContent);
  down();
  await waitFor(() => expect(waiting).toHaveLength(1));
  down();
  await waitFor(() => expect(keys()).toEqual(["BIL-2", "BIL-3", "BIL-1"]));
  await act(async () => waiting[0]!());
  await waitFor(() => expect(waiting).toHaveLength(2));
  await act(() => new Promise((r) => setTimeout(r, 30)));
  expect(keys()).toEqual(["BIL-2", "BIL-3", "BIL-1"]);
  await act(async () => waiting[1]!());
  await waitFor(() => expect(saved).toEqual(["t2", "t3", "t1"]));
});
