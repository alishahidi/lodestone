import { useQueryClient, type QueryClient } from "@tanstack/react-query";
import { act, cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LogPage, Packet, Run, Task, TaskDetail } from "@/bindings";
import { aCheckpoint, aMessage, anAsk, aProject, aRun as run, aTask } from "@/test/data";
import { entry, take } from "@/test/pick";
import { renderWithProviders } from "@/test/render";
import { useDrafts } from "@/stores/drafts";
import { TaskDrawer } from "./TaskDrawer";

const mocks = vi.hoisted(() => ({
  taskDetail: vi.fn(),
  taskDiff: vi.fn(),
  runLog: vi.fn(),
  taskCheckpoints: vi.fn(),
  taskGoBack: vi.fn(),
  projectGet: vi.fn(),
  workNow: vi.fn(),
  runPacket: vi.fn(),
  taskRetry: vi.fn(),
  taskSkip: vi.fn(),
  taskAccept: vi.fn(),
  taskTakeOut: vi.fn(),
  taskPutBack: vi.fn(),
  projectGoOn: vi.fn(),
  permissionAnswer: vi.fn(),
  taskMessage: vi.fn(),
  taskCancel: vi.fn(),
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
const detail = (t: Task, ...runs: Run[]): TaskDetail => ({ task: t, runs, needs_elsewhere: [], blocks_elsewhere: [], branch: "lodestone/rates-7k2q", max_attempts: 2, tokens: 0, over_estimate: false, asks: [], messages: [], pausing: false, cancelling: false });
const page = (text: string, change: Partial<LogPage> = {}): LogPage => ({
  lines: [{ kind: "said", parent: null, text }], next: 10, cut: false, more: false, ...change,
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
    mocks.taskCheckpoints.mockResolvedValue([]);
  });

  it("lists the checkpoints below the attempts, and none for a task without them", async () => {
    const at = new Date(2026, 1, 3, 9, 5).getTime();
    const start = aCheckpoint("c1", { kind: "start", files: [], created_at: at });
    mocks.taskCheckpoints.mockResolvedValue([start, aCheckpoint("c2", { files: ["a/Rate.java", "b/Money.java"], created_at: at })]);
    const { unmount } = show(task());
    await tab("History");
    const kept = (await screen.findByRole("heading", { name: "Checkpoints in this attempt" })).parentElement!;
    expect(within(kept).getAllByRole("listitem").map((li) => li.textContent)).toEqual([
      "3 Feb, 09:05:00Start of attempt 1Go back to here", "3 Feb, 09:05:00Rate.java and 1 moreGo back to here",
    ]);
    unmount();
    // Of more than one attempt, "this" would be wrong.
    mocks.taskCheckpoints.mockResolvedValue([start, aCheckpoint("c3", { kind: "start", attempt: 2, files: [] })]);
    const second = show(task());
    await tab("History");
    expect(await screen.findByRole("heading", { name: "Checkpoints" })).toBeInTheDocument();
    second.unmount();
    mocks.taskCheckpoints.mockClear().mockResolvedValue([]);
    show(task({ status: "done" }));
    await tab("History");
    await waitFor(() => expect(mocks.taskCheckpoints).toHaveBeenCalledOnce());
    expect(screen.queryByRole("heading", { name: /Checkpoints/ })).toBeNull();
  });

  it.each(["needs_human", "failed", "paused"] as const)("goes back to a checkpoint from the history of a task that is %s", async (status) => {
    mocks.taskCheckpoints.mockResolvedValue([aCheckpoint("c1"), aCheckpoint("c2", { files: ["src/Money.java"] })]);
    mocks.taskGoBack.mockResolvedValue(task({ status: "ready" }));
    mocks.projectGoOn.mockResolvedValue({ id: "p1" });
    show(task({ status }));
    await tab("History");
    (await button(/^Go back to here: Money\.java/)).focus();
    // Held down, or pressed twice: only the dialog opens.
    await userEvent.keyboard("{Enter}{Enter}");
    const dialog = await screen.findByRole("dialog", { name: "Go back in BIL-1" });
    expect(dialog).toHaveFocus();
    expect(mocks.taskGoBack).not.toHaveBeenCalled();
    expect(dialog).toHaveTextContent("after a step changed src/Money.java.");
    // Nobody works on it, so nothing ends.
    expect(dialog).not.toHaveTextContent("ends at once");
    await userEvent.type(within(dialog).getByRole("textbox"), " Half up.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Retry with this prompt" }));
    expect(mocks.taskGoBack).toHaveBeenCalledExactlyOnceWith("t1", "c2", "retry", "Totals need a rate. Half up.");
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Go back in BIL-1" })).toBeNull());
    expect(mocks.projectGoOn).toHaveBeenCalledWith("p1", "t1");
  });

  it("offers the way back below the reason when the session went in circles", async () => {
    const circles = { run_id: "r1", error: "No rate", count: 3, checkpoint_id: "c1", steps: 2 };
    mocks.projectGet.mockResolvedValue(aProject("p1", "w1", "billing-api"));
    mocks.workNow.mockResolvedValue({ running: [], commits: [], ended: [], needs_you: [{ task: other("t7", "BIL-7", {}), circles: null }, { task: task(), circles }] });
    mocks.taskGoBack.mockResolvedValue(task({ status: "paused" }));
    show(task());
    await userEvent.click(await button("Roll back 2 steps"));
    expect(mocks.workNow).toHaveBeenCalledWith("w1");
    expect(mocks.taskGoBack).toHaveBeenCalledExactlyOnceWith("t1", "c1", "files", null);
    expect(screen.getAllByRole("button", { name: "Say something and try again" })).toHaveLength(1);
  });

  it("only lists the checkpoints of a task that waits to go on", async () => {
    mocks.taskCheckpoints.mockResolvedValue([aCheckpoint("c1")]);
    show(task({ status: "ready" }));
    await tab("History");
    expect(await screen.findByText("Rate.java")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^(Roll|Go) back/ })).toBeNull();
  });

  it("names the tasks of other projects that it waits for, and those that wait for it", async () => {
    const elsewhere = (key: string, status: Task["status"]) => ({ id: key, project_id: "p9", key, title: "x", status });
    mocks.taskDetail.mockResolvedValue({ ...detail(task()), needs_elsewhere: [elsewhere("LIB-3", "done")], blocks_elsewhere: [elsewhere("WEB-7", "todo")] });
    show(task());
    const drawer = await screen.findByRole("dialog", { name: "Add rate" });
    await waitFor(() => expect(drawer).toHaveTextContent("NeedsBIL-0, done; LIB-3, done"));
    expect(drawer).toHaveTextContent("BlocksBIL-2, WEB-7");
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

  it("shows no criteria where nobody reviews the work", async () => {
    const answered = task({ way: "answer", status: "done" });
    mocks.taskDetail.mockResolvedValue(detail(answered));
    show(answered);
    await screen.findByText("changes no files");
    expect(screen.queryByText("Acceptance criteria")).toBeNull();
    cleanup();
    const quick = task({ way: "quick", status: "done", scope_paths: ["**"] });
    mocks.taskDetail.mockResolvedValue(detail(quick));
    show(quick);
    await screen.findByText("all files");
    expect(screen.queryByText("Acceptance criteria")).toBeNull();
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
    await tab("Checks");
    expect(await screen.findByText(/This attempt is not checked yet/)).toBeInTheDocument();
  });

  it("shows only the messages that wait, below the log of a task that runs", async () => {
    const now = task({ status: "in_progress" });
    const messages = [aMessage("Use cents.", { heard_at: 5 }), aMessage("Also the README.")];
    mocks.taskDetail.mockResolvedValue({ ...detail(now, run("r1", { exit_status: "running", ended_at: null })), messages });
    show(now);
    const waiting = await screen.findByRole("list", { name: "Messages that wait" });
    expect(waiting).toHaveTextContent("Also the README.");
    expect(waiting).not.toHaveTextContent("Use cents.");
    expect(screen.getByRole("textbox", { name: "Message to BIL-1" })).toBeInTheDocument();
  });

  it("lets the user resume a paused task, or decide about it", async () => {
    const paused = task({ status: "paused", status_reason: null, attempts: 0 });
    mocks.taskDetail.mockResolvedValue({ ...detail(paused, run("r1", { exit_status: "paused" })), messages: [aMessage("Use cents.")] });
    show(paused);
    expect(await button("Resume BIL-1")).toBeEnabled();
    expect(await entry("More for BIL-1", /^Skip/)).not.toHaveAttribute("aria-disabled");
    expect(screen.getByRole("menuitem", { name: /^Mark as done/ })).not.toHaveAttribute("aria-disabled");
    const again = screen.getByRole("menuitem", { name: /^Say something and try again/ });
    expect(again).toHaveAttribute("aria-disabled", "true");
    expect(again).toHaveTextContent("Send it a message, then resume it.");
    await userEvent.click(again);
    expect(screen.queryByRole("dialog", { name: "Try BIL-1 again" })).toBeNull();
    await userEvent.keyboard("{Escape}");
    expect(await screen.findByText("M, attempt 1 of 2")).toBeInTheDocument();
    expect(await screen.findByRole("list", { name: "Messages that wait" })).toHaveTextContent("Waits until it goes on: Use cents.");
    await tab("History");
    expect(await screen.findByText(/paused/, { selector: "li *" })).toBeInTheDocument();
  });

  it("shows the change file by file, and says when there is none", async () => {
    mocks.taskDiff.mockResolvedValue({ patch: "diff --git a/a.ts b/a.ts\n--- a/a.ts\n+++ b/a.ts\n@@ -1 +1 @@\n-1\n+2\n", cut: true });
    const { unmount } = show(task());
    await tab("Changes");
    expect(await screen.findByRole("region", { name: "Diff of a.ts" })).toHaveTextContent("+2");
    expect(screen.getByText("+1 -1")).toBeInTheDocument();
    expect(screen.getByText(/too long to show/)).toBeInTheDocument();
    unmount();
    mocks.taskDiff.mockResolvedValue(null);
    show(task());
    await tab("Changes");
    expect(await screen.findByText("This task has no change.")).toBeInTheDocument();
  });

  it("lists what the design review found as sentences, not as the output of a program", async () => {
    const output = "1. To correct: a.tsx: It has no name.\n2. Could be better: b.tsx: It is long.";
    const design = { kind: "design" as const, status: "failed" as const, detail: "1 to correct, 1 could be better.", output };
    mocks.taskDetail.mockResolvedValue(detail(task(), run("r1", { report: { checks: [design], criteria: [] } })));
    show(task());
    await tab("Checks");
    expect(await screen.findByText("Design review: failed")).toBeInTheDocument();
    const lines = screen.getAllByRole("listitem").map((li) => li.textContent);
    expect(lines).toContain("2. Could be better: b.tsx: It is long.");
    expect(screen.queryByRole("region", { name: /Output of/ })).toBeNull();
  });

  it("shows each check with its word and output, and the log of an older run", async () => {
    const runs = [run("r1", { report }), run("r2", { kind: "verify", exit_status: "failed", error: "No connection" })];
    mocks.taskDetail.mockResolvedValue(detail(task(), ...runs));
    show(task());
    await tab("Checks");
    expect(await screen.findByText("Tests: failed")).toBeInTheDocument();
    expect(screen.getByText("1 failed")).toBeInTheDocument();
    expect(screen.getAllByRole("listitem").map((li) => li.textContent)).toContain("2. Not met: No test.");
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
    await tab("What it was told");
    expect(await screen.findByText("about 2.6k tokens")).toBeInTheDocument();
    expect(mocks.runPacket).toHaveBeenLastCalledWith("r2");
    const panel = screen.getByRole("tabpanel");
    const parts = within(panel).getAllByRole("listitem").map((li) => li.textContent);
    expect(parts).toEqual([
      "RulesRULES.md, only its beginning: it has about 3000 tokens1.5k",
      "Files to start from12 of 95 files, the closest first900",
      "Lodestone's instructionshow to work200",
    ]);
    const text = screen.getByRole("region", { name: "The whole text" });
    expect(text).toHaveTextContent("Add a rate");
    expect(text).toHaveAttribute("tabindex", "0");
    expect(within(panel).getByText(/The sizes are estimates.*CLAUDE\.md/)).toBeInTheDocument();
    const widths = [...within(panel).getByRole("img", { name: /Share of each part/ }).children].map((part) => (part as HTMLElement).style.flexGrow);
    expect(widths).toEqual(["1500", "900", "200"]);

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
    await tab("What it was told");
    expect(await screen.findByText("It is put together when the work on this task starts.")).toBeInTheDocument();
    unmount();
    const now = task({ status: "in_progress" });
    mocks.taskDetail.mockResolvedValue(detail(now, run("s", { kind: "summarize" })));
    const first = show(now);
    await tab("What it was told");
    expect(await screen.findByText("It is put together now, before the work starts.")).toBeInTheDocument();
    first.unmount();
    mocks.taskDetail.mockResolvedValue(detail(task(), run("r1")));
    mocks.runPacket.mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
    show(task());
    await tab("What it was told");
    expect(await screen.findByText("Could not read the context packet")).toBeInTheDocument();
    mocks.runPacket.mockResolvedValue({ prompt: "Told", parts: [] });
    await userEvent.click(await button("Try again"));
    expect(await screen.findByText("Told")).toBeInTheDocument();
  });

  it("says that a packet is of an earlier attempt, and goes back to the newest", async () => {
    const now = task({ status: "in_progress" });
    const going = { exit_status: "running" as const, ended_at: null };
    mocks.runPacket.mockImplementation(async (id: string): Promise<Packet> => ({ prompt: `Told ${id}`, parts: [] }));
    // The next attempt is prepared: its files are looked at, and nobody was told anything yet.
    mocks.taskDetail.mockResolvedValue(detail(now, run("r1"), run("r2"), run("s", { kind: "summarize", ...going })));
    const { unmount } = show(now);
    await tab("What it was told");
    expect(await screen.findByText("Told r2")).toBeInTheDocument();
    expect(screen.getByText(/packet of this attempt is put together now/)).toBeInTheDocument();
    unmount();

    mocks.taskDetail.mockResolvedValue(detail(now, run("r1"), run("r2", going)));
    show(now);
    await tab("What it was told");
    expect(await screen.findByText("Told r2")).toBeInTheDocument();
    expect(screen.queryByText(/earlier attempt|put together now/)).toBeNull();
    await tab("History");
    await userEvent.click((await screen.findAllByRole("button", { name: /Show the context packet/ })).at(-1)!);
    expect(await screen.findByText("Told r1")).toBeInTheDocument();
    expect(screen.getByText(/This is an earlier attempt/)).toBeInTheDocument();
    await tab("Log");
    await tab("What it was told");
    expect(await screen.findByText("Told r2")).toBeInTheDocument();
  });

  it("keeps the keyboard on what the history opened, and tells attempts of one day apart", async () => {
    const day = new Date(2026, 1, 3, 9, 5).getTime();
    mocks.taskDetail.mockResolvedValue(detail(task(), run("r1", { started_at: day }), run("r2", { started_at: day + 600_000 })));
    mocks.runPacket.mockResolvedValue({ prompt: "Told", parts: [] });
    show(task());
    for (const [what, opened] of [["the context packet", "What it was told"], ["the log", "Log"]] as const) {
      await tab("History");
      (await button(`Show ${what} of 3 Feb, 09:05`)).focus();
      await userEvent.keyboard("{Enter}");
      expect(await screen.findByText(/started 3 Feb, 09:05/)).toBeInTheDocument();
      expect(screen.getByRole("tab", { name: opened })).toHaveFocus();
    }
  });

  it("keeps saying that a packet was not kept when it cannot be read again", async () => {
    mocks.runPacket.mockResolvedValueOnce(null).mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
    let client: QueryClient | undefined;
    const Client = () => {
      client = useQueryClient();
      return null;
    };
    renderWithProviders(<><Client /><TaskDrawer task={task()} all={[]} onClose={onClose} /></>);
    await tab("What it was told");
    await screen.findByText(/was not kept/);
    await act(() => client!.invalidateQueries({ queryKey: ["task"] }));
    await waitFor(() => expect(client!.isFetching()).toBe(0));
    expect(mocks.runPacket.mock.calls.length).toBeGreaterThan(1);
    expect(screen.getByText(/was not kept/)).toBeInTheDocument();
  });

  it("begins the retry with a message that was half written when the session ended", async () => {
    useDrafts.getState().write("t1", { message: "Round half up" });
    mocks.taskRetry.mockResolvedValue(task({ status: "ready" }));
    mocks.projectGoOn.mockResolvedValue(aProject("p1", "w1", "billing-api", "running"));
    show(task());
    await userEvent.click(await button(/Say something and try again/));
    expect(screen.getByRole("textbox", { name: "What should be different?" })).toHaveValue("Round half up");
    await userEvent.click(await button("Try again"));
    await waitFor(() => expect(mocks.taskRetry).toHaveBeenCalledWith("t1", "Round half up", false));
    await waitFor(() => expect(useDrafts.getState().drafts.t1?.message).toBeUndefined());
  });

  it("shows what Claude Code asks above the field where the user answers", async () => {
    show(task({ status: "needs_human", status_reason: "Nothing was changed. Claude Code said: application.yaml names two senders. Which one is right?" }));
    await userEvent.click(await button(/Say something and try again/));
    const dialog = screen.getByRole("dialog", { name: "Try BIL-1 again" });
    expect(within(dialog).getByText("application.yaml names two senders. Which one is right?")).toBeVisible();
    expect(within(dialog).getByText("Claude Code said")).toBeVisible();
  });

  it("does not say that Claude Code said it when Lodestone did", async () => {
    show(task({ status: "failed", status_reason: "The tests failed." }));
    await userEvent.click(await button(/Say something and try again/));
    const dialog = screen.getByRole("dialog", { name: "Try BIL-1 again" });
    expect(within(dialog).getByText("The tests failed.")).toBeVisible();
    expect(within(dialog).queryByText("Claude Code said")).toBeNull();
  });

  it("tries it again with what the user says", async () => {
    show(task());
    await userEvent.click(await button(/Say something and try again/));
    await userEvent.type(screen.getByRole("textbox", { name: "What should be different?" }), "Round half up.");
    mocks.taskRetry.mockRejectedValueOnce({ code: "invalid", message: "BIL-1 changed.", details: null });
    await userEvent.click(await button("Try again"));
    // The words are not lost when it does not work.
    expect(await screen.findByRole("alert")).toHaveTextContent("BIL-1 changed.");
    expect(screen.getByRole("textbox")).toHaveValue("Round half up.");
    mocks.taskRetry.mockResolvedValue(task({ status: "ready" }));
    mocks.projectGoOn.mockResolvedValue({ id: "p1" });
    await userEvent.click(await button("Try again"));
    expect(mocks.taskRetry).toHaveBeenLastCalledWith("t1", "Round half up.", false);
    await waitFor(() => expect(screen.queryByRole("textbox")).toBeNull());
    expect(mocks.projectGoOn).toHaveBeenCalledWith("p1", "t1");
  });

  it("asks before it skips or accepts, and says why that did not work", async () => {
    show(task());
    await take("More for BIL-1", /^Skip/);
    const skip = await screen.findByRole("dialog", { name: "Skip BIL-1?" });
    await userEvent.click(within(skip).getByRole("button", { name: "Cancel" }));
    expect(mocks.taskSkip).not.toHaveBeenCalled();

    mocks.taskDiff.mockResolvedValue({ patch: "diff --git a/a.ts b/a.ts\n@@ -1 +1 @@\n-1\n+2\n", cut: false });
    mocks.taskAccept.mockRejectedValue({ code: "invalid", message: "Another task changed the same lines.", details: null });
    await take("More for BIL-1", /^Mark as done/);
    const done = await screen.findByRole("dialog", { name: "Mark BIL-1 as done?" });
    expect(await within(done).findByText(/The file it changed comes into your folder, not committed/)).toBeInTheDocument();
    await userEvent.click(within(done).getByRole("button", { name: "Mark as done" }));
    expect(await within(done).findByRole("alert")).toHaveTextContent("the same lines");
  });

  it("decides nothing while it is worked on, and offers nothing when it is over", async () => {
    const { unmount } = show(task({ status: "in_progress" }));
    await userEvent.click(await button("More for BIL-1"));
    for (const name of [/try again/, /^Skip/, /^Mark as done/]) expect(screen.getByRole("menuitem", { name })).toHaveAttribute("aria-disabled", "true");
    unmount();
    show(task({ status: "done", status_reason: null, commit_sha: "e41f0a93bc52" }));
    expect(await screen.findByText("came into your folder")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "More for BIL-1" })).toBeNull();
  });

  it("takes finished work out of the folder, and puts it back", async () => {
    const landed = task({ status: "done", status_reason: null, commit_sha: "e41f0a93bc52" });
    const here = (t: Task) => mocks.taskDetail.mockResolvedValue(detail(t));
    here(landed);
    mocks.taskTakeOut.mockRejectedValueOnce({ code: "git", message: "The same lines of a.ts were changed since. Nothing was written.", details: null });
    const { unmount } = show(landed);
    expect(await screen.findByText("came into your folder")).toBeInTheDocument();
    await userEvent.click(await button("Take it out again"));
    expect(await screen.findByRole("alert")).toHaveTextContent("Nothing was written");
    expect(mocks.taskTakeOut).toHaveBeenCalledWith("t1");
    unmount();
    const out = { ...landed, status: "skipped" as const, status_reason: "You took it out of your folder." };
    here(out);
    const second = show(out);
    await userEvent.click(await button("Put it back in my folder"));
    expect(mocks.taskPutBack).toHaveBeenCalledWith("t1");
    second.unmount();
    // One that the user skipped was never there.
    const skipped = { ...out, status_reason: null };
    here(skipped);
    show(skipped);
    expect(await screen.findByText("not in your folder")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Put it back in my folder" })).toBeNull();
  });

  it("keeps the log of the session while something looks at it", async () => {
    const t = task({ status: "in_progress", status_reason: null });
    mocks.taskDetail.mockResolvedValue(detail(t, run("r1", { exit_status: "running", ended_at: null }), run("w1", { kind: "watch" })));
    mocks.runLog.mockResolvedValue(page("I add the rate."));
    show(t);
    await waitFor(() => expect(mocks.runLog).toHaveBeenCalledWith("r1", null));
    expect(mocks.runLog).not.toHaveBeenCalledWith("w1", null);
    await userEvent.click(screen.getByRole("tab", { name: "History" }));
    expect(await screen.findByText(/Focus check/)).toBeInTheDocument();
  });

  it("shows what its session asks, and answers it", async () => {
    const t = task({ status: "in_progress", status_reason: null });
    mocks.taskDetail.mockResolvedValue({ ...detail(t), asks: [anAsk({ tool: "WebFetch", what: "https://example.com" })] });
    mocks.permissionAnswer.mockResolvedValue(null);
    show(t);
    const ask = await screen.findByRole("region", { name: "BIL-1 asks" });
    expect(ask).toHaveTextContent("Asks to use WebFetch");
    expect(screen.getByText("BIL-1 asks to use WebFetch")).toHaveAttribute("role", "status");
    mocks.taskDetail.mockResolvedValue(detail(t));
    await waitFor(() => expect(within(ask).getByRole("button", { name: "Allow once" })).toHaveAttribute("aria-disabled", "false"), { timeout: 2000 });
    await userEvent.click(within(ask).getByRole("button", { name: "Allow once" }));
    expect(mocks.permissionAnswer).toHaveBeenCalledWith("a1", true);
    await waitFor(() => expect(screen.queryByRole("region", { name: "BIL-1 asks" })).toBeNull());
    expect(screen.getByRole("dialog")).toHaveFocus();
  });

  it("says why it cannot load", async () => {
    mocks.taskDetail.mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
    show(task());
    expect(await screen.findByRole("alert")).toHaveTextContent("The database is locked.");
  });

  it("keeps a message that is half written while another tab is open", async () => {
    mocks.taskDetail.mockResolvedValue(detail(task({ status: "in_progress" }), run("r1", { exit_status: "running", ended_at: null })));
    show(task({ status: "in_progress" }));
    await userEvent.type(await screen.findByRole("textbox", { name: "Message to BIL-1" }), "Also the");
    await tab("Changes");
    await tab("Log");
    expect(await screen.findByRole("textbox", { name: "Message to BIL-1" })).toHaveValue("Also the");
  });

  it("cancels a task that is worked on, and says that its session ends", async () => {
    const [now, runs] = [task({ status: "in_progress" }), run("r1", { exit_status: "running", ended_at: null })];
    mocks.taskDetail.mockResolvedValue(detail(now, runs));
    mocks.taskCancel.mockImplementation(async () => (mocks.taskDetail.mockResolvedValue({ ...detail(now, runs), cancelling: true }), null));
    show(now);
    await userEvent.click(await button("Cancel BIL-1"));
    const dialog = await screen.findByRole("dialog", { name: "Cancel BIL-1?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Why?" }), "Wrong file.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel the task" }));
    expect(mocks.taskCancel).toHaveBeenCalledExactlyOnceWith("t1", "Wrong file.");
    expect(await button("Cancelling BIL-1")).toHaveAttribute("aria-disabled", "true");
    expect(await button("Pause BIL-1")).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("textbox", { name: "Message to BIL-1" })).toHaveAttribute("readonly");
  });

  it("forgets a prompt that was sent, and keeps one that was not", async () => {
    mocks.taskCheckpoints.mockResolvedValue([aCheckpoint("c1")]);
    mocks.projectGoOn.mockResolvedValue({ id: "p1" });
    show(task());
    await tab("History");
    const open = async () => {
      await userEvent.click(await button(/^Go back to here/));
      return within(await screen.findByRole("dialog", { name: "Go back in BIL-1" }));
    };
    const first = await open();
    await userEvent.type(first.getByRole("textbox"), " Half up.");
    await userEvent.click(first.getByRole("button", { name: "Keep it as it is" }));
    const second = await open();
    expect(second.getByRole("textbox")).toHaveValue("Totals need a rate. Half up.");
    mocks.taskGoBack.mockResolvedValue(task());
    await userEvent.click(second.getByRole("button", { name: "Retry with this prompt" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Go back in BIL-1" })).toBeNull());
    expect((await open()).getByRole("textbox")).toHaveValue("Totals need a rate.");
  });
});
