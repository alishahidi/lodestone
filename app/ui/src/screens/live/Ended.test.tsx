// What Live does with tasks that ended.
import { act, cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import type { EndedTask, Task, WorkItem, WorkNow } from "@/bindings";
import { useFollowWork } from "@/queries/hooks";
import { useDrafts } from "@/stores/drafts";
import { useEndedStore } from "@/stores/ended";
import { useTaskRuns } from "@/stores/tasks";
import { aRun, aTask } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { LiveScreen } from "./LiveScreen";

const h = vi.hoisted(() => {
  const listeners: Record<string, (e: { payload: unknown }) => void> = {};
  const ev = (n: string) => ({ listen: (f: (e: { payload: unknown }) => void) => ((listeners[n] = f), Promise.resolve(() => {})) });
  return { listeners, commands: { workNow: vi.fn(), runLog: vi.fn(), taskCheckpoints: vi.fn(), taskMessage: vi.fn(), taskRetry: vi.fn(), projectGoOn: vi.fn() }, events: { workChanged: ev("work"), taskProgress: ev("progress") } };
});
vi.mock("@/bindings", () => ({ commands: h.commands, events: h.events }));

const done = { status: "done" as const, commit_sha: "4f1c2ab90d3e" };
const item = (n: number, change: Partial<Task> = {}): WorkItem => ({
  task: aTask(n, { status: "in_progress", order: n, ...change }),
  project: "billing-api",
  run: aRun(`r${n}`, change.status ? {} : { exit_status: "running", ended_at: null }),
  over_estimate: false, reviews: [], unread: [], pausing: false, cancelling: false, circles: null,
});
const ended = (n: number, change: Partial<Task> = done, next: EndedTask["next"] = null): EndedTask => ({ item: item(n, change), ended_at: 1000 + n, next });
const nothing: WorkNow = { running: [], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], finished: [], asks: [] };
const work = (change: Partial<WorkNow>) => h.commands.workNow.mockResolvedValue({ ...nothing, ...change });
/** The same as {@link work}, and the window hears that something changed. */
const becomes = async (change: Partial<WorkNow>) => {
  work(change);
  await act(async () => h.listeners.work?.({ payload: { project_id: "p1" } }));
};
const Followed = () => (useFollowWork(), <LiveScreen />);
const show = () => renderWithProviders(<Followed />, { route: "/w/w1/live", path: "/w/:ws/live" });
const pane = (n: number) => screen.findByRole("article", { name: `BIL-${n} live` });
const keys = () => screen.queryAllByRole("article").map((p) => p.getAttribute("aria-label")?.split(" ")[0]);

beforeEach(() => {
  vi.resetAllMocks();
  localStorage.clear();
  useTaskRuns.setState({ runs: {} });
  useEndedStore.setState({ seen: [], closed: [] });
  h.commands.runLog.mockResolvedValue({ lines: [{ kind: "said", parent: null, text: "I begin." }], next: 1, cut: false, more: false });
  h.commands.taskCheckpoints.mockResolvedValue([]);
});

it("keeps the pane of a task that ends in its place, with its log, how it ended and what comes next", async () => {
  work({ running: [item(1), item(2)] });
  show();
  const first = await pane(1);
  const log = await within(first).findByRole("log");
  log.focus();
  await becomes({ running: [item(2), item(3)], ended: [ended(1, done, { kind: "task", id: "t3", key: "BIL-3", runs: true })] });
  await waitFor(() => expect(first).toHaveTextContent("Done. Its commit is 4f1c2ab."));
  expect(within(first).getByRole("link", { name: "Commit 4f1c2ab of BIL-1" })).toHaveAttribute("href", "/p/p1/board?task=t1");
  expect(first).toHaveTextContent("BIL-3 runs now.");
  // The next one comes first, and the others stay in their order. The log is the same one.
  expect(keys()).toEqual(["BIL-3", "BIL-1", "BIL-2"]);
  expect(within(first).getByRole("log")).toBe(log);
  expect(log).toHaveFocus();
  expect(within(first).queryByRole("button", { name: /Pause|Cancel/ })).toBeNull();
});

it("keeps the reader in the log of the work while it is reviewed and when the task ends", async () => {
  h.commands.runLog.mockImplementation(async (run: string) => ({ lines: [{ kind: "said", parent: null, text: `I am ${run}.` }], next: 1, cut: false, more: false }));
  const review = aRun("v1", { kind: "verify", exit_status: "running", ended_at: null, model: "haiku" });
  work({ running: [item(1)] });
  show();
  const log = await within(await pane(1)).findByRole("log");
  log.focus();
  await becomes({ running: [{ ...item(1, { status: "verifying" }), reviews: [review] }] });
  await waitFor(() => expect(h.commands.runLog).toHaveBeenCalledWith("v1", null));
  // What goes on now is the review.
  expect(await pane(1)).toHaveTextContent("haiku");
  await becomes({ ended: [{ ...ended(1), item: { ...item(1, done), reviews: [review] } }] });
  await waitFor(async () => expect(await pane(1)).toHaveTextContent("Its commit is"));
  expect(within(await pane(1)).getByRole("log")).toBe(log);
  expect(log).toHaveFocus();
});

it("shows a task that ended before Live ever saw it run", async () => {
  work({ running: [item(2)], ended: [ended(1)] });
  show();
  await pane(1);
  expect(keys()).toEqual(["BIL-2", "BIL-1"]);
});

it("shows what was seen no more when Live is opened anew, unless nothing runs", async () => {
  work({ running: [item(2)], ended: [ended(1)] });
  show();
  await pane(1);
  // Also after the next look, as long as Live is open.
  await becomes({ running: [item(2)], ended: [ended(1)] });
  expect(keys()).toEqual(["BIL-2", "BIL-1"]);
  cleanup();
  show();
  await pane(2);
  expect(keys()).toEqual(["BIL-2"]);
  cleanup();
  work({ ended: [ended(1)] });
  show();
  await pane(1);
  expect(screen.getByRole("heading", { name: "Last tasks" })).toBeInTheDocument();
  expect(screen.queryByText(/Start an approved plan/)).toBeNull();
});

it("does not count a pane as seen while the window is hidden", async () => {
  const hidden = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
  work({ running: [item(2)], ended: [ended(1)] });
  show();
  await pane(1);
  expect(useEndedStore.getState().seen).toEqual([]);
  hidden.mockReturnValue("visible");
  act(() => void document.dispatchEvent(new Event("visibilitychange")));
  expect(useEndedStore.getState().seen).toEqual(["t1 1001"]);
  hidden.mockRestore();
});

it("closes a pane with the keyboard for good, and goes on in the next one", async () => {
  work({ ended: [ended(2), ended(1)] });
  show();
  within(await pane(2)).getByRole("button", { name: "Close BIL-2" }).focus();
  await userEvent.keyboard("{Enter}");
  expect(keys()).toEqual(["BIL-1"]);
  expect(await pane(1)).toHaveFocus();
  cleanup();
  show();
  await pane(1);
  expect(keys()).toEqual(["BIL-1"]);
  await userEvent.click(screen.getByRole("button", { name: "Close BIL-1" }));
  expect(screen.getByText(/Start an approved plan/)).toBeInTheDocument();
});

it("closes all that ended at once, and leaves what runs", async () => {
  work({ running: [item(3)], ended: [ended(2), ended(1)] });
  show();
  await pane(1);
  await userEvent.click(screen.getByRole("button", { name: "Close all that ended" }));
  expect(keys()).toEqual(["BIL-3"]);
});

it("shows a task again that was closed, tried again and ended again", async () => {
  work({ running: [item(3)], ended: [ended(1)] });
  show();
  await pane(1);
  await userEvent.click(screen.getByRole("button", { name: "Close BIL-1" }));
  await becomes({ running: [item(3)], ended: [{ ...ended(1), ended_at: 5000 }] });
  await pane(1);
});

it("keeps a message that is half written and the keyboard in it, and hands it to the retry", async () => {
  const stuck = { status: "needs_human" as const, status_reason: "Tests: npm test ended with code 1." };
  work({ running: [item(1)] });
  show();
  const box = await screen.findByRole("textbox", { name: "Message to BIL-1" });
  await userEvent.type(box, "Round half up");
  await becomes({ needs_you: [item(1, stuck)], ended: [ended(1, stuck, { kind: "needs_you" })] });
  await waitFor(() => expect(box).toHaveAttribute("readonly"));
  expect(box).toHaveFocus();
  expect(box).toHaveValue("Round half up");
  expect(box).toHaveAccessibleDescription(/Its session ended/);
  expect(await pane(1)).toHaveTextContent("Tests: npm test ended with code 1.");
  expect(await pane(1)).toHaveTextContent("It needs you.");
});

it("keeps a half written message also when the task became a commit, until its pane is closed", async () => {
  work({ running: [item(1)] });
  show();
  await userEvent.type(await screen.findByRole("textbox", { name: "Message to BIL-1" }), "Also the");
  await becomes({ commits: [item(1, done)], ended: [ended(1)] });
  await waitFor(() => expect(screen.getByRole("textbox")).toHaveAttribute("readonly"));
  expect(screen.getByRole("textbox")).toHaveValue("Also the");
  await userEvent.click(screen.getByRole("button", { name: "Close BIL-1" }));
  expect(useDrafts.getState().drafts).toEqual({});
});

it("gives the keyboard to the pane when the button that had it goes away", async () => {
  work({ running: [item(1)] });
  show();
  (await screen.findByRole("button", { name: "Pause BIL-1" })).focus();
  await becomes({ ended: [ended(1)] });
  await waitFor(() => expect(screen.queryByRole("button", { name: "Pause BIL-1" })).toBeNull());
  expect(await pane(1)).toHaveFocus();
});

it("does not take the start of the next task for the end of everything", async () => {
  const seen = [ended(2), ended(1)];
  useEndedStore.setState({ seen: ["t2 1002", "t1 1001"] });
  work({ running: [item(3)], ended: seen });
  show();
  await pane(3);
  await becomes({ ended: [ended(3, done, { kind: "task", id: "t4", key: "BIL-4", runs: false }), ...seen] });
  await waitFor(async () => expect(await pane(3)).toHaveTextContent("BIL-4 starts next."));
  expect(keys()).toEqual(["BIL-3"]);
  await becomes({ ended: [ended(3, done, { kind: "plan_finished" }), ...seen] });
  await waitFor(() => expect(keys()).toEqual(["BIL-3", "BIL-2", "BIL-1"]));
});
