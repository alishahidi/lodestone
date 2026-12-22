import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LogPage, Packet, Run, Task, TaskDetail } from "@/bindings";
import { aRun as run, aTask } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { TaskDrawer } from "./TaskDrawer";

const mocks = vi.hoisted(() => ({
  taskDetail: vi.fn(),
  taskDiff: vi.fn(),
  runLog: vi.fn(),
  runPacket: vi.fn(),
  taskRetry: vi.fn(),
  taskSkip: vi.fn(),
  taskAccept: vi.fn(),
  projectStart: vi.fn(),
}));
vi.mock("sonner", () => ({ toast: { success: vi.fn(), error: vi.fn() } }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const task = (change: Partial<Task> = {}): Task =>
  aTask(1, {
    title: "Add `rate`", description: "Totals need a rate.", size: "m", acceptance_criteria: ["It rounds", "It is `tested`"],
    depends_on: ["t0"], status: "needs_human", status_reason: "Tests: 1 failed", attempts: 2, ...change,
  });
const other = (id: string, key: string, change: Partial<Task>) => task({ id, key, depends_on: [], ...change });
const all = (t: Task) => [t, other("t0", "BIL-0", { status: "done" }), other("t2", "BIL-2", { depends_on: ["t1"], status: "todo" })];
const report = {
  checks: [
    { kind: "test" as const, status: "failed" as const, detail: "npm test ended with code 1", output: "1 failed" },
    { kind: "review" as const, status: "skipped" as const, detail: "The tests failed first" },
  ],
  criteria: [
    { number: 1, met: true, reason: "See rate.ts." },
    { number: 2, met: false, reason: "No test." },
  ],
};
const detail = (t: Task, ...runs: Run[]): TaskDetail => ({ task: t, runs, branch: "lodestone/rates-7k2q", max_attempts: 2 });
const page = (text: string, change: Partial<LogPage> = {}): LogPage => ({
  lines: [{ kind: "said", nested: false, text }], next: 10, cut: false, more: false, ...change,
});
const onClose = vi.fn();
const show = (t: Task) => renderWithProviders(<TaskDrawer task={t} all={all(t)} onClose={onClose} />);
const tab = async (name: string) => userEvent.click(await screen.findByRole("tab", { name }));
const button = (name: string | RegExp) => screen.findByRole("button", { name });

describe("Task drawer", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.taskDetail.mockResolvedValue(detail(task(), run("r1", { report })));
    mocks.taskDiff.mockResolvedValue(null);
    mocks.runLog.mockResolvedValue(page("I begin."));
  });

  it("tells what the task is, what it waits for, and which criteria are met", async () => {
    show(task());
    const drawer = await screen.findByRole("dialog", { name: "Add rate" });
    expect(await within(drawer).findByText("M, attempt 2 of 2")).toBeInTheDocument();
    expect(drawer).toHaveTextContent("Tests: 1 failed");
    expect(drawer).toHaveTextContent("NeedsBIL-0, done");
    expect(drawer).toHaveTextContent("BlocksBIL-2");
    expect(drawer).toHaveTextContent("Branchlodestone/rates-7k2q");
    const criteria = within(drawer).getAllByRole("listitem").map((li) => li.textContent);
    expect(criteria).toEqual(["metIt rounds", "not metIt is tested"]);
  });

  it("does not show what was found about work that is thrown away", async () => {
    const again = task({ status: "ready", attempts: 0 });
    mocks.taskDetail.mockResolvedValue(detail(again, run("r1", { report })));
    show(again);
    await screen.findByText("M");
    expect(screen.getAllByText("not looked at yet")).toHaveLength(2);
  });

  it("reads only what is new in the log of a run that goes on", async () => {
    const now = task({ status: "in_progress" });
    mocks.taskDetail.mockResolvedValue(detail(now, run("r1", { report }), run("r2", { exit_status: "running", ended_at: null })));
    mocks.runLog.mockResolvedValueOnce(page("I begin.", { more: true })).mockResolvedValue(page("I go on.", { next: 20 }));
    show(now);
    await waitFor(() => expect(mocks.runLog).toHaveBeenCalledWith("r2", null));
    await waitFor(() => expect(mocks.runLog).toHaveBeenCalledWith("r2", 10));
    await waitFor(() => expect(mocks.runLog).toHaveBeenCalledWith("r2", 20), { timeout: 3000 });
    await tab("Verifier");
    expect(await screen.findByText(/This attempt is not checked yet/)).toBeInTheDocument();
  });

  it("shows the change file by file, and says when there is none", async () => {
    mocks.taskDiff.mockResolvedValue({ patch: "diff --git a/a.ts b/a.ts\n--- a/a.ts\n+++ b/a.ts\n@@ -1 +1 @@\n-1\n+2\n", cut: true });
    const { unmount } = show(task());
    await tab("Diff");
    expect(await screen.findByRole("region", { name: "Diff of a.ts" })).toHaveTextContent("+2");
    expect(screen.getByText("+1 -1")).toBeInTheDocument();
    expect(screen.getByText(/too long to show/)).toBeInTheDocument();
    unmount();
    mocks.taskDiff.mockResolvedValue(null);
    show(task());
    await tab("Diff");
    expect(await screen.findByText("This task has no change.")).toBeInTheDocument();
  });

  it("shows each check with its word and output, and the log of an older run", async () => {
    const runs = [run("r1", { report }), run("r2", { kind: "verify", exit_status: "failed", error: "No connection" })];
    mocks.taskDetail.mockResolvedValue(detail(task(), ...runs));
    show(task());
    await tab("Verifier");
    expect(await screen.findByText("Tests: failed")).toBeInTheDocument();
    expect(screen.getByText("1 failed")).toBeInTheDocument();
    expect(screen.getByText("2. Not met: No test.")).toBeInTheDocument();
    await tab("History");
    expect(await screen.findByText("Review failed")).toBeInTheDocument();
    expect(screen.getByText("No connection")).toBeInTheDocument();
    const logs = screen.getAllByRole("button", { name: /Show the log/ });
    await userEvent.click(logs.at(-1)!);
    await waitFor(() => expect(mocks.runLog).toHaveBeenLastCalledWith("r1", null));
  });

  it("shows what the newest work was told, part by part, and an older one from the history", async () => {
    const packet = (prompt: string): Packet => ({
      prompt,
      parts: [
        { kind: "rules", tokens: 1500, note: "RULES.md, only its beginning: it has about 3000 tokens" },
        { kind: "map", tokens: 900, note: "12 of 95 files, the closest first" },
        { kind: "instructions", tokens: 200, note: "how to work" },
      ],
    });
    const runs = [run("r0", { kind: "summarize" }), run("r1"), run("r2"), run("r3", { kind: "verify" })];
    mocks.taskDetail.mockResolvedValue(detail(task(), ...runs));
    mocks.runPacket.mockImplementation(async (id: string) => (id === "r2" ? packet("Add a rate") : null));
    show(task());
    await tab("Context packet");
    expect(await screen.findByText("about 2.6k tokens")).toBeInTheDocument();
    expect(mocks.runPacket).toHaveBeenLastCalledWith("r2");
    const panel = screen.getByRole("tabpanel");
    const parts = within(panel).getAllByRole("listitem").map((li) => li.textContent);
    expect(parts).toEqual([
      "RulesRULES.md, only its beginning: it has about 3000 tokens1.5k",
      "Files to start from12 of 95 files, the closest first900",
      "Lodestone's instructionshow to work200",
    ]);
    expect(screen.getByLabelText("The whole text")).toHaveTextContent("Add a rate");

    await tab("History");
    expect(await screen.findByText("File overview ended")).toBeInTheDocument();
    // Only the work has a packet, not the review or the overview.
    const older = screen.getAllByRole("button", { name: /Show the context packet/ });
    expect(older).toHaveLength(2);
    await userEvent.click(older.at(-1)!);
    expect(await screen.findByText("What this run was told was not kept.")).toBeInTheDocument();
    expect(mocks.runPacket).toHaveBeenLastCalledWith("r1");
  });

  it("says when there is no packet yet, and when it cannot be read", async () => {
    mocks.taskDetail.mockResolvedValue(detail(task({ status: "ready" })));
    const { unmount } = show(task({ status: "ready" }));
    await tab("Context packet");
    expect(await screen.findByText("It is put together when the work on this task starts.")).toBeInTheDocument();
    unmount();
    mocks.taskDetail.mockResolvedValue(detail(task(), run("r1")));
    mocks.runPacket.mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
    show(task());
    await tab("Context packet");
    expect(await screen.findByText("Could not read the context packet")).toBeInTheDocument();
  });

  it("tries it again with what the user says", async () => {
    show(task());
    await userEvent.click(await button(/Retry with feedback/));
    await userEvent.type(screen.getByRole("textbox", { name: "What should be different?" }), "Round half up.");
    mocks.taskRetry.mockRejectedValueOnce({ code: "invalid", message: "BIL-1 changed.", details: null });
    await userEvent.click(await button("Try again"));
    // The words are not lost when it does not work.
    expect(await screen.findByRole("alert")).toHaveTextContent("BIL-1 changed.");
    expect(screen.getByRole("textbox")).toHaveValue("Round half up.");
    mocks.taskRetry.mockResolvedValue(task({ status: "ready" }));
    mocks.projectStart.mockResolvedValue({ id: "p1" });
    await userEvent.click(await button("Try again"));
    expect(mocks.taskRetry).toHaveBeenLastCalledWith("t1", "Round half up.");
    await waitFor(() => expect(screen.queryByRole("textbox")).toBeNull());
    expect(mocks.projectStart).toHaveBeenCalledWith("p1");
  });

  it("asks before it skips or accepts, and says why that did not work", async () => {
    show(task());
    await userEvent.click(await button("Skip"));
    const skip = await screen.findByRole("dialog", { name: "Skip BIL-1?" });
    await userEvent.click(within(skip).getByRole("button", { name: "Cancel" }));
    expect(mocks.taskSkip).not.toHaveBeenCalled();

    mocks.taskDiff.mockResolvedValue({ patch: "diff --git a/a.ts b/a.ts\n@@ -1 +1 @@\n-1\n+2\n", cut: false });
    mocks.taskAccept.mockRejectedValue({ code: "invalid", message: "Another task changed the same lines.", details: null });
    await userEvent.click(await button("Mark done"));
    const done = await screen.findByRole("dialog", { name: "Mark BIL-1 as done?" });
    expect(await within(done).findByText(/The file it changed becomes a commit on lodestone\/rates-7k2q/)).toBeInTheDocument();
    await userEvent.click(within(done).getByRole("button", { name: "Mark done" }));
    expect(await within(done).findByRole("alert")).toHaveTextContent("the same lines");
  });

  it("decides nothing while it is worked on, and offers nothing when it is over", async () => {
    const { unmount } = show(task({ status: "in_progress" }));
    for (const name of [/Retry/, "Skip", "Mark done"]) expect(await button(name)).toBeDisabled();
    unmount();
    show(task({ status: "done", status_reason: null, commit_sha: "e41f0a93bc52" }));
    expect(await screen.findByText("e41f0a9")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Skip" })).toBeNull();
  });

  it("says why it cannot load", async () => {
    mocks.taskDetail.mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
    show(task());
    expect(await screen.findByRole("alert")).toHaveTextContent("The database is locked.");
  });
});
