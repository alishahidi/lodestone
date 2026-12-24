import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { toast } from "sonner";
import type { Circles, Permission, Task } from "@/bindings";
import { aCheckpoint, aMessage, anAsk, aProject, aRun, aTask } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { useDismissed } from "@/stores/circles";
import { useTaskRuns } from "@/stores/tasks";
import { LiveScreen } from "./LiveScreen";

const mocks = vi.hoisted(() => ({ workNow: vi.fn(), runLog: vi.fn(), taskCheckpoints: vi.fn(), taskRetry: vi.fn(), taskGoBack: vi.fn(), permissionAnswer: vi.fn(), taskMessage: vi.fn(), taskPause: vi.fn(), taskResume: vi.fn(), taskCancel: vi.fn(), projectGoOn: vi.fn() }));
vi.mock("sonner", () => ({ toast: { error: vi.fn(), success: vi.fn() } }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const going = { exit_status: "running" as const, ended_at: null };
const item = (n: number, project: string, change: Partial<Task> = {}) => ({
  task: aTask(n, { status: "in_progress", project_id: project, ...change }),
  project,
  run: aRun(`r${n}`, going),
  reviews: [], unread: [], pausing: false, cancelling: false,
});
const now = (...running: unknown[]) => mocks.workNow.mockResolvedValue({ running, paused: [], plans: [], needs_you: [], commits: [], ended: [], asks: [] });
const show = () => renderWithProviders(<LiveScreen />, { route: "/w/w1/live", path: "/w/:ws/live" });

describe("Live", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    useTaskRuns.setState({ runs: {} });
    useDismissed.setState({ runs: new Set() });
    const lines = [{ kind: "tool", tool: "Edit", call: "1", parent: null, text: "Rate.java" }];
    mocks.runLog.mockResolvedValue({ lines, next: 1, cut: false, more: false });
    mocks.taskCheckpoints.mockResolvedValue([]);
  });

  const kept = [
    aCheckpoint("c1", { kind: "start", attempt: 2, files: [], created_at: new Date(2026, 1, 3, 9, 5).getTime() }),
    aCheckpoint("c2", { call: "1", files: ["src/Rate.java", "src/Money.java", "README.md"] }),
  ];

  it("shows the checkpoints of a task in the place of its log, and marks them on its tape", async () => {
    now(item(1, "billing-api"), item(2, "web-app"));
    mocks.taskCheckpoints.mockImplementation(async (id: string) => (id === "t1" ? kept : []));
    show();
    const pane = await screen.findByRole("article", { name: "BIL-1 live" });
    expect(await within(pane).findByRole("img", { name: /1 to change files.* 2 checkpoints/ })).toBeInTheDocument();
    const button = within(pane).getByRole("button", { name: "Checkpoints of BIL-1" });
    expect(button).toHaveAttribute("aria-expanded", "false");
    button.focus();
    await userEvent.keyboard("{Enter}");
    expect(button).toHaveAttribute("aria-expanded", "true");
    expect(button).toHaveFocus();
    expect(within(pane).queryByRole("log")).toBeNull();
    const list = within(pane).getByRole("radiogroup", { name: "Checkpoints of BIL-1" });
    const [start, newest] = within(list).getAllByRole("radio");
    expect(start).toHaveAccessibleName(/^Start of attempt 2.*09:05:00$/);
    expect(newest).toHaveAccessibleName(/^Rate\.java and 2 more/);
    expect(newest).toBeChecked();
    expect(within(list).getByTitle(/src\/Money\.java/)).toBeInTheDocument();
    // The other pane keeps its log.
    expect(screen.getAllByRole("log")).toHaveLength(1);
    await userEvent.click(button);
    expect(await within(pane).findByRole("log")).toBeInTheDocument();
  });

  /** The pane of BIL-1 with its checkpoints open. */
  const opened = async (change: Partial<Task> = {}) => {
    now(item(1, "billing-api", { description: "Round the rate.", ...change }));
    mocks.taskCheckpoints.mockResolvedValue(kept);
    mocks.projectGoOn.mockResolvedValue(aProject("billing-api", "w1", "billing-api", "running"));
    mocks.taskGoBack.mockResolvedValue(aTask(1));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Checkpoints of BIL-1" }));
    return screen.findByRole("article", { name: "BIL-1 live" });
  };
  const locked = { code: "storage", message: "The database is locked.", details: null };

  it("rolls the files back to the chosen checkpoint, and says what that means first", async () => {
    const pane = await opened();
    await userEvent.click(await within(pane).findByRole("radio", { name: /^Start of attempt 2/ }));
    expect(pane).toHaveTextContent("The files of 3 Feb, 09:05:00, when attempt 2 began. What is there now is kept as a checkpoint too.");
    const button = within(pane).getByRole("button", { name: "Roll back files to here" });
    expect(button).toHaveAccessibleDescription(/Pauses it.*still knows everything.*Its session ends at once, not after its step/);
    await userEvent.click(button);
    expect(mocks.taskGoBack).toHaveBeenCalledExactlyOnceWith("t1", "c1", "files", null);
    expect(await within(pane).findByRole("log")).toBeInTheDocument();
    expect(mocks.projectGoOn).not.toHaveBeenCalled();
    expect(toast.success).toHaveBeenCalledWith("The files of BIL-1 went back. Resume it to go on.");
    expect(within(pane).getByRole("button", { name: "Checkpoints of BIL-1" })).toHaveFocus();
  });

  it("forks from the newest checkpoint, and starts the project", async () => {
    const pane = await opened();
    const fork = await within(pane).findByRole("button", { name: "Fork a new attempt from here" });
    expect(fork).toHaveAccessibleDescription(/Does not know what came later/);
    await userEvent.click(fork);
    expect(mocks.taskGoBack).toHaveBeenCalledExactlyOnceWith("t1", "c2", "fork", null);
    await waitFor(() => expect(mocks.projectGoOn).toHaveBeenCalledWith("billing-api", "t1"));
    // The session had said nothing yet when it began.
    await userEvent.click(within(pane).getByRole("button", { name: "Checkpoints of BIL-1" }));
    await userEvent.click(await within(pane).findByRole("radio", { name: /^Start of attempt 2/ }));
    expect(within(pane).getByRole("button", { name: /^Fork/ })).toHaveAccessibleDescription(/with a new session/);
  });

  it("keeps the edited prompt after an error and after a look at the log", async () => {
    const pane = await opened();
    const box = await within(pane).findByRole("textbox", { name: "Or try again from here with an edited prompt" });
    expect(box).toHaveValue("Round the rate.");
    const retry = within(pane).getByRole("button", { name: "Retry with this prompt" });
    await userEvent.clear(box);
    expect(retry).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(retry);
    expect(mocks.taskGoBack).not.toHaveBeenCalled();
    await userEvent.type(box, "Round it half up.");
    mocks.taskGoBack.mockRejectedValueOnce(locked);
    await userEvent.click(retry);
    expect(await within(pane).findByRole("alert")).toHaveTextContent("The database is locked.");
    expect(box).toHaveValue("Round it half up.");
    expect(retry).toHaveFocus();
    const toggle = within(pane).getByRole("button", { name: "Checkpoints of BIL-1" });
    await userEvent.click(toggle);
    await userEvent.click(toggle);
    expect(within(pane).getByRole("textbox", { name: /edited prompt/ })).toHaveValue("Round it half up.");
    await userEvent.click(within(pane).getByRole("button", { name: "Retry with this prompt" }));
    expect(mocks.taskGoBack).toHaveBeenLastCalledWith("t1", "c2", "retry", "Round it half up.");
  });

  it("does one thing at a time", async () => {
    const pane = await opened({ description: "" });
    expect(await within(pane).findByRole("textbox", { name: /edited prompt/ })).toHaveValue("Task 1");
    let end = () => {};
    mocks.taskGoBack.mockReturnValue(new Promise<Task>((resolve) => (end = () => resolve(aTask(1)))));
    const files = within(pane).getByRole("button", { name: "Roll back files to here" });
    // The second comes before the screen knows of the first.
    files.click();
    within(pane).getByRole("button", { name: "Fork a new attempt from here" }).click();
    await waitFor(() => expect(files).toHaveAttribute("aria-disabled", "true"));
    await userEvent.click(within(pane).getByRole("button", { name: "Retry with this prompt" }));
    expect(mocks.taskGoBack).toHaveBeenCalledOnce();
    end();
    expect(await within(pane).findByRole("log")).toBeInTheDocument();
  });

  it("says so when the files are back and the project does not start", async () => {
    const pane = await opened();
    mocks.projectGoOn.mockRejectedValue(new Error("Claude Code was not found."));
    await userEvent.click(await within(pane).findByRole("button", { name: "Fork a new attempt from here" }));
    await waitFor(() => expect(toast.error).toHaveBeenCalledWith("BIL-1 is ready, but its project did not start", { description: "Claude Code was not found." }));
    expect(toast.success).not.toHaveBeenCalled();
  });

  it("does not change what is chosen when the session goes on", async () => {
    const pane = await opened();
    expect(await within(pane).findByRole("radio", { name: /^Rate/ })).toBeChecked();
    mocks.taskCheckpoints.mockResolvedValue([...kept, aCheckpoint("c3", { files: ["src/Later.java"] })]);
    expect(await within(pane).findByRole("radio", { name: /^Later/ }, { timeout: 5000 })).not.toBeChecked();
    expect(within(pane).getByRole("radio", { name: /^Rate/ })).toBeChecked();
  }, 10_000);

  it("keeps a message that is half written while the checkpoints are open", async () => {
    now(item(1, "billing-api"));
    mocks.taskCheckpoints.mockResolvedValue(kept);
    show();
    await userEvent.type(await screen.findByRole("textbox", { name: "Message to BIL-1" }), "Also the");
    await userEvent.click(screen.getByRole("button", { name: "Checkpoints of BIL-1" }));
    expect(screen.queryByRole("textbox", { name: "Message to BIL-1" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Checkpoints of BIL-1" }));
    expect(screen.getByRole("textbox", { name: "Message to BIL-1" })).toHaveValue("Also the");
  });

  it("does not mark the checkpoints of another run on the tape", async () => {
    now(item(1, "billing-api"));
    mocks.taskCheckpoints.mockResolvedValue([aCheckpoint("c0", { kind: "start", run_id: "r0" }), ...kept]);
    show();
    expect(await screen.findByRole("img", { name: / 2 checkpoints$/ })).toBeInTheDocument();
  });

  it("says when there is no checkpoint yet, and when they cannot be read", async () => {
    now(item(1, "billing-api"));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Checkpoints of BIL-1" }));
    expect(await screen.findByText(/No checkpoint yet/)).toBeInTheDocument();
    cleanup();
    mocks.taskCheckpoints.mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Checkpoints of BIL-1" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("The database is locked.");
    mocks.taskCheckpoints.mockResolvedValue(kept);
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("Start of attempt 2")).toBeInTheDocument();
  });

  it("has a pane with the log and the tape of each task that runs", async () => {
    now(item(1, "billing-api"), item(2, "web-app", { status: "verifying" }));
    show();
    expect(await screen.findByText("2 tasks in 2 projects")).toBeInTheDocument();
    const second = screen.getByRole("article", { name: "BIL-2 live" });
    expect(second).toHaveTextContent("web-app");
    expect(second).toHaveTextContent("verifying");
    expect(within(second).getByRole("link", { name: "BIL-2" })).toHaveAttribute("href", "/p/web-app/board?task=t2");
    expect(await within(second).findByRole("log", { name: "Log of BIL-2" })).toBeInTheDocument();
    expect(within(second).getByRole("img", { name: /1 to change files/ })).toBeInTheDocument();
    expect(mocks.runLog).toHaveBeenCalledWith("r1", null);
    await userEvent.click(screen.getByRole("button", { name: "List" }));
    expect(screen.getAllByRole("article")).toHaveLength(2);
  });

  it("sends a message to one task, and shows it until the session has read it", async () => {
    now(item(1, "billing-api"), item(2, "web-app"));
    mocks.taskMessage.mockImplementation(async (_: string, text: string) => {
      now({ ...item(1, "billing-api"), reviews: [], unread: [aMessage(text)] }, item(2, "web-app"));
      return aMessage(text);
    });
    show();
    const box = await screen.findByRole("textbox", { name: "Message to BIL-1" });
    await userEvent.type(box, "  {Enter}");
    expect(mocks.taskMessage).not.toHaveBeenCalled();
    await userEvent.type(box, "Also the README.{Enter}");
    expect(mocks.taskMessage).toHaveBeenCalledExactlyOnceWith("t1", "  Also the README.");
    const waiting = await screen.findByRole("list", { name: "Messages that wait" });
    expect(waiting).toHaveTextContent("Also the README.");
    expect(screen.getByRole("article", { name: "BIL-1 live" })).toContainElement(waiting);
    expect(box).toHaveValue("");
    expect(box).toHaveFocus();
  });

  it("keeps a message that could not be sent, and says why", async () => {
    now(item(1, "billing-api"));
    mocks.taskMessage.mockRejectedValue(new Error("No session works on BIL-1 now."));
    show();
    const box = await screen.findByRole("textbox", { name: "Message to BIL-1" });
    await userEvent.type(box, "Also the README.");
    await userEvent.click(screen.getByRole("button", { name: "Send to BIL-1" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("No session works on BIL-1 now.");
    expect(box).toHaveValue("Also the README.");
  });

  it("takes no message while the work is checked", async () => {
    now(item(1, "billing-api", { status: "verifying" }));
    show();
    const box = await screen.findByRole("textbox", { name: "Message to BIL-1" });
    expect(box).toHaveAttribute("readonly");
    expect(box).toHaveAccessibleDescription(/checked now/);
  });

  it("pauses one task, and says that its step ends first", async () => {
    now(item(1, "billing-api"), item(2, "web-app"));
    mocks.taskPause.mockImplementation(async () => {
      now({ ...item(1, "billing-api"), pausing: true }, item(2, "web-app"));
      return null;
    });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Pause BIL-1" }));
    expect(mocks.taskPause).toHaveBeenCalledExactlyOnceWith("t1");
    const pausing = await screen.findByRole("button", { name: "Pausing BIL-1" });
    expect(pausing).toHaveAttribute("aria-disabled", "true");
    expect(pausing).toHaveAccessibleDescription(/finishes its step/);
    await userEvent.click(pausing);
    expect(mocks.taskPause).toHaveBeenCalledOnce();
    expect(screen.getByRole("button", { name: "Pause BIL-2" })).toBeEnabled();
  });

  it("keeps a pane for a paused task, and goes on with it and its project", async () => {
    const paused = { ...item(1, "billing-api", { status: "paused" }), run: aRun("r1", { exit_status: "paused" }) };
    mocks.workNow.mockResolvedValue({ running: [], paused: [paused], plans: [], needs_you: [], commits: [], ended: [], asks: [] });
    mocks.taskResume.mockResolvedValue(aTask(1, { status: "ready" }));
    mocks.projectGoOn.mockResolvedValue(aProject("billing-api", "w1", "billing-api", "running"));
    show();
    expect(await screen.findByText("Nothing runs, 1 task is paused")).toBeInTheDocument();
    const pane = screen.getByRole("article", { name: "BIL-1 live" });
    expect(await within(pane).findByRole("log")).toBeInTheDocument();
    expect(within(pane).getByRole("textbox", { name: "Message to BIL-1" })).not.toHaveAttribute("readonly");
    await userEvent.click(within(pane).getByRole("button", { name: "Resume BIL-1" }));
    await waitFor(() => expect(mocks.projectGoOn).toHaveBeenCalledWith("billing-api", "t1"));
    expect(mocks.taskResume).toHaveBeenCalledWith("t1");
  });

  it("asks why a task is cancelled before it ends its session", async () => {
    now(item(1, "billing-api"));
    mocks.taskCancel.mockResolvedValue(null);
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Cancel BIL-1" }));
    expect(mocks.taskCancel).not.toHaveBeenCalled();
    const dialog = screen.getByRole("dialog", { name: "Cancel BIL-1?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Why?" }), "Wrong file.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel the task" }));
    expect(mocks.taskCancel).toHaveBeenCalledExactlyOnceWith("t1", "Wrong file.");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("leaves a pane in its place when its task pauses", async () => {
    const [first, second] = [item(1, "billing-api", { status: "paused" }), item(2, "web-app")];
    mocks.workNow.mockResolvedValue({ running: [second], paused: [first], plans: [], needs_you: [], commits: [], ended: [], asks: [] });
    show();
    const panes = await screen.findAllByRole("article");
    expect(panes.map((p) => p.getAttribute("aria-label"))).toEqual(["BIL-1 live", "BIL-2 live"]);
  });

  it("says why a task could not be paused", async () => {
    now(item(1, "billing-api"));
    mocks.taskPause.mockRejectedValue(new Error("BIL-1 cannot be paused: it is verifying."));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Pause BIL-1" }));
    await waitFor(() => expect(toast.error).toHaveBeenCalledWith("BIL-1 was not paused", { description: "BIL-1 cannot be paused: it is verifying." }));
  });

  const stopped = (n: number, change: Partial<Circles> = {}) => ({
    ...item(n, "web-app", { status: "needs_human", attempts: 1 }),
    circles: { run_id: `r${n}`, error: "Cannot find name DateRange", count: 3, checkpoint_id: "c4", steps: 2, ...change },
  });
  const inCircles = (needs_you: unknown[], ...running: unknown[]) =>
    mocks.workNow.mockResolvedValue({ running, paused: [], plans: [], needs_you, commits: [], ended: [], asks: [] });

  it("says that a session went in circles, also when nothing runs, and rolls its files back", async () => {
    inCircles([stopped(19)]);
    mocks.taskGoBack.mockResolvedValue(aTask(19, { status: "paused" }));
    show();
    expect(await screen.findByRole("alert")).toHaveTextContent(/^BIL-19 stopped\. The same error came back 3 times: "Cannot find name DateRange"$/);
    const band = screen.getByRole("region", { name: "BIL-19 stopped" });
    expect(screen.getByRole("link", { name: "Open projects" })).toBeInTheDocument();
    // It appears under the mouse, so at first it does nothing.
    await userEvent.click(within(band).getByRole("button", { name: "Roll back 2 steps" }));
    expect(mocks.taskGoBack).not.toHaveBeenCalled();
    await userEvent.click(await ready("Roll back 2 steps"));
    expect(mocks.taskGoBack).toHaveBeenCalledExactlyOnceWith("t19", "c4", "files", null);
    expect(mocks.projectGoOn).not.toHaveBeenCalled();
  });

  it("tries it again with feedback, in the dialog of the drawer", async () => {
    inCircles([stopped(19)], item(1, "billing-api"));
    mocks.taskRetry.mockResolvedValue(aTask(19, { status: "ready" }));
    show();
    await userEvent.click(await ready("Retry with feedback"));
    const dialog = screen.getByRole("dialog", { name: "Try BIL-19 again" });
    await userEvent.type(within(dialog).getByRole("textbox"), "Import it.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Try again" }));
    expect(mocks.taskRetry).toHaveBeenCalledExactlyOnceWith("t19", "Import it.");
    expect(screen.getByRole("article", { name: "BIL-1 live" })).toBeInTheDocument();
  });

  it("offers only what can be done, one task at a time, and leaves a closed one closed", async () => {
    inCircles([stopped(19, { checkpoint_id: null, steps: 0 }), stopped(20, { steps: 1 }), item(21, "web-app", { status: "failed" })], item(1, "billing-api"));
    const { unmount } = show();
    const band = await screen.findByRole("region", { name: "BIL-19 stopped" });
    expect(band).toHaveTextContent("1 more task after this one");
    // That number can change while the user reads, and is not worth saying the rest again.
    expect(within(band).getByRole("alert")).not.toHaveTextContent("more task");
    expect(within(band).queryByRole("button", { name: /Roll back/ })).toBeNull();
    await userEvent.click(await ready("Dismiss BIL-19"));
    expect(screen.getByRole("alert")).toHaveTextContent("BIL-20 stopped");
    expect(screen.getByRole("region", { name: "BIL-20 stopped" })).not.toHaveTextContent("more task");
    expect(screen.getByRole("button", { name: "Roll back 1 step" })).toBeInTheDocument();
    await userEvent.click(await ready("Dismiss BIL-20"));
    expect(screen.queryByRole("alert")).toBeNull();
    unmount();
    // A new run of the same task that went in circles too is news.
    inCircles([stopped(19), stopped(20, { run_id: "r99" })]);
    show();
    expect(await screen.findByRole("alert")).toHaveTextContent("BIL-20 stopped");
  });

  it("says why the files could not go back", async () => {
    inCircles([stopped(19)]);
    mocks.taskGoBack.mockRejectedValue(locked);
    show();
    await userEvent.click(await ready("Roll back 2 steps"));
    expect(await screen.findByText("The database is locked.")).toBeInTheDocument();
    expect(await ready("Roll back 2 steps")).toHaveFocus();
  });

  /** The button, when it does something: right after a question appears it does not. */
  const ready = async (name: string) => {
    await waitFor(() => expect(screen.getByRole("button", { name })).not.toHaveAttribute("aria-disabled", "true"), { timeout: 2000 });
    return screen.getByRole("button", { name });
  };
  const asking = (...asks: Permission[]) =>
    mocks.workNow.mockResolvedValue({ running: [item(1, "billing-api"), item(2, "web-app")], paused: [], plans: [], needs_you: [], commits: [], ended: [], asks });

  it("shows what a session asks in its own pane, one at a time, and answers it once", async () => {
    asking(anAsk(), anAsk({ id: "a2", what: "docker compose down" }));
    mocks.permissionAnswer.mockResolvedValue(null);
    show();
    const ask = await screen.findByRole("region", { name: "BIL-1 asks" });
    expect(screen.getByRole("article", { name: "BIL-1 live" })).toContainElement(ask);
    expect(ask).toHaveTextContent("Asks to run a command");
    expect(ask).toHaveTextContent("docker compose up -d");
    expect(ask).toHaveTextContent("It would work outside this folder.");
    expect(ask).toHaveTextContent("1 more question after this");
    expect(ask).not.toHaveTextContent("docker compose down");
    asking(anAsk({ id: "a2", what: "docker compose down" }));
    // The second click hits the next question, which nobody has read yet.
    await userEvent.dblClick(await ready("Allow once"));
    expect(await screen.findByText("docker compose down")).toBeInTheDocument();
    expect(screen.getByRole("article", { name: "BIL-1 live" })).toHaveFocus();
    await userEvent.click(screen.getByRole("button", { name: "Allow once" }));
    expect(mocks.permissionAnswer.mock.calls).toEqual([["a1", true]]);
    asking();
    await userEvent.click(await ready("Deny"));
    expect(mocks.permissionAnswer).toHaveBeenLastCalledWith("a2", false);
    await waitFor(() => expect(screen.queryByRole("region", { name: "BIL-1 asks" })).toBeNull());
  });

  it("says so when an answer came too late, and keeps the keyboard", async () => {
    asking(anAsk());
    show();
    const allow = await ready("Allow once");
    mocks.permissionAnswer.mockImplementation(() => {
      asking();
      return Promise.reject({ code: "invalid", message: "This question does not wait any more.", details: null });
    });
    await userEvent.click(allow);
    await waitFor(() => expect(screen.queryByRole("button", { name: "Allow once" })).toBeNull());
    expect(toast.error).toHaveBeenCalledWith("The answer did not reach the session", { description: "This question does not wait any more." });
    expect(screen.getByRole("article", { name: "BIL-1 live" })).toHaveFocus();
  });

  it("says what happens before Claude Code starts, and what is wrong with one log", async () => {
    now({ ...item(1, "billing-api"), run: null }, item(2, "web-app"));
    mocks.runLog.mockRejectedValue({ code: "log", message: "The log of this run cannot be read.", details: null });
    show();
    expect(await screen.findByText(/checked as it is, before Claude Code starts/)).toBeInTheDocument();
    expect(await screen.findByRole("alert")).toHaveTextContent("cannot be read");
  });

  it("shows the file overview while a task is prepared, but not the run of the last try", async () => {
    useTaskRuns.getState().setProgress("t1", { attempt: 2, step: "preparing", activity: { kind: "thinking" } });
    now({ ...item(1, "billing-api"), run: aRun("s1", { ...going, kind: "summarize", model: "haiku" }) });
    const { unmount } = show();
    const pane = await screen.findByRole("article", { name: "BIL-1 live" });
    expect(pane).toHaveTextContent("file overview");
    expect(pane).toHaveTextContent("haiku");
    expect(await within(pane).findByRole("log")).toBeInTheDocument();
    unmount();
    now({ ...item(1, "billing-api"), run: aRun("r1", { exit_status: "failed" }) });
    show();
    expect(await screen.findByText(/checked as it is, before Claude Code starts/)).toBeInTheDocument();
  });

  it("says so when nothing runs, and when it cannot load", async () => {
    now();
    const { unmount } = show();
    expect(await screen.findByRole("link", { name: "Open projects" })).toHaveAttribute("href", "/w/w1/projects");
    unmount();
    mocks.workNow.mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
    show();
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent("The database is locked."));
  });
});

describe("Review of phase 10", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    useTaskRuns.setState({ runs: {} });
    useDismissed.setState({ runs: new Set() });
    mocks.runLog.mockResolvedValue({ lines: [{ kind: "tool", tool: "Edit", call: "1", parent: null, text: "Rate.java" }], next: 1, cut: false, more: false });
    mocks.taskCheckpoints.mockResolvedValue([]);
  });
  const circling = (change: Partial<Circles> = {}) => ({
    ...item(19, "web-app", { status: "needs_human", attempts: 1 }),
    circles: { run_id: "r19", error: "Cannot find name DateRange", count: 3, checkpoint_id: "c4", steps: 2, ...change },
  });
  const work = (change: object) => mocks.workNow.mockResolvedValue({ running: [], paused: [], plans: [], needs_you: [], commits: [], ended: [], asks: [], ...change });
  const settled = async (name: string) => {
    await waitFor(() => expect(screen.getByRole("button", { name })).toHaveAttribute("aria-disabled", "false"), { timeout: 2000 });
    return screen.getByRole("button", { name });
  };

  it("keeps the feedback that is being written when the last task that runs ends", async () => {
    work({ running: [item(1, "billing-api")], needs_you: [circling()] });
    show();
    await userEvent.click(await settled("Retry with feedback"));
    await userEvent.type(within(screen.getByRole("dialog")).getByRole("textbox"), "Import it from dates.ts.");
    work({ needs_you: [circling()] });
    expect(await screen.findByText("Nothing runs", {}, { timeout: 5000 })).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Try BIL-19 again" })).toBeInTheDocument();
    expect(within(screen.getByRole("dialog")).getByRole("textbox")).toHaveValue("Import it from dates.ts.");
  }, 10_000);

  it("keeps a message that is half written when its paused task is resumed", async () => {
    const [paused, runs] = [item(1, "billing-api", { status: "paused" }), item(1, "billing-api")];
    const other = item(2, "web-app");
    work({ running: [other], paused: [paused] });
    // Between the two it is ready, and in neither list.
    mocks.taskResume.mockImplementation(async () => (work({ running: [other] }), aTask(1, { status: "ready" })));
    mocks.projectGoOn.mockResolvedValue(aProject("billing-api", "w1", "billing-api", "running"));
    show();
    await userEvent.type(await screen.findByRole("textbox", { name: "Message to BIL-1" }), "Also the README");
    await userEvent.click(screen.getByRole("button", { name: "Resume BIL-1" }));
    await waitFor(() => expect(screen.queryByRole("article", { name: "BIL-1 live" })).toBeNull());
    work({ running: [runs, other] });
    expect(await screen.findByRole("textbox", { name: "Message to BIL-1" }, { timeout: 5000 })).toHaveValue("Also the README");
  }, 10_000);

  it("says that the files did not go back when the task left Live meanwhile", async () => {
    mocks.taskCheckpoints.mockResolvedValue([aCheckpoint("c1")]);
    work({ running: [item(1, "billing-api"), item(2, "web-app")] });
    let fail = () => {};
    mocks.taskGoBack.mockReturnValue(new Promise((_, no) => (fail = () => no({ code: "git", message: "The files are locked.", details: null }))));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Checkpoints of BIL-1" }));
    await userEvent.click(await screen.findByRole("button", { name: "Roll back files to here" }));
    // The backend has ended the session, so the task is no longer among those that run.
    work({ running: [item(2, "web-app")], needs_you: [item(1, "billing-api", { status: "needs_human" })] });
    expect(await screen.findByText("1 task in 1 project", {}, { timeout: 5000 })).toBeInTheDocument();
    // Its pane waits for the files. Then it goes, and the words beside the button with it.
    const pane = screen.getByRole("article", { name: "BIL-1 live" });
    for (const name of ["Pause BIL-1", "Cancel BIL-1"]) expect(within(pane).getByRole("button", { name })).toHaveAttribute("aria-disabled", "true");
    fail();
    await waitFor(() => expect(screen.queryByRole("article", { name: "BIL-1 live" })).toBeNull());
    expect(toast.error).toHaveBeenCalledExactlyOnceWith("The files of BIL-1 did not go back", { description: "The files are locked." });
  }, 10_000);

  it("shows that a cancelled task is ending until its session has ended", async () => {
    // As in the backend: the command only asks the session to end, which can take five seconds.
    work({ running: [item(1, "billing-api")] });
    mocks.taskCancel.mockImplementation(async () => (work({ running: [{ ...item(1, "billing-api"), cancelling: true }] }), null));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Cancel BIL-1" }));
    await userEvent.click(screen.getByRole("button", { name: "Cancel the task" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const pane = screen.getByRole("article", { name: "BIL-1 live" });
    expect(pane).toHaveTextContent(/cancelling|cancelled|stopping|ending/i);
    // Nothing else can be done with it meanwhile.
    const cancelling = within(pane).getByRole("button", { name: "Cancelling BIL-1" });
    for (const button of [cancelling, within(pane).getByRole("button", { name: "Pause BIL-1" })]) {
      expect(button).toHaveAttribute("aria-disabled", "true");
      await userEvent.click(button);
    }
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(mocks.taskPause).not.toHaveBeenCalled();
    const box = within(pane).getByRole("textbox", { name: "Message to BIL-1" });
    expect(box).toHaveAttribute("readonly");
    expect(box).toHaveAccessibleDescription(/session ends now/);
  });

  it("has no empty quotes when the error of a session in circles had no words", async () => {
    work({ needs_you: [circling({ error: "" })] });
    show();
    expect(await screen.findByRole("alert")).not.toHaveTextContent('""');
  });

  it("tells two checkpoints of one file in one minute apart", async () => {
    const at = new Date(2026, 1, 3, 9, 5).getTime();
    mocks.taskCheckpoints.mockResolvedValue([aCheckpoint("c1", { created_at: at + 5000 }), aCheckpoint("c2", { created_at: at + 40_000 })]);
    work({ running: [item(1, "billing-api")] });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Checkpoints of BIL-1" }));
    const [one, two] = await screen.findAllByRole("radio");
    expect(one!.closest("label")!.textContent).not.toBe(two!.closest("label")!.textContent);
  });

  it("cancels once, and waits in its dialog until the screen knows", async () => {
    work({ running: [item(1, "billing-api")] });
    let end = () => {};
    mocks.taskCancel.mockReturnValue(new Promise((resolve) => (end = () => resolve(null))));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Cancel BIL-1" }));
    const dialog = screen.getByRole("dialog", { name: "Cancel BIL-1?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel the task" }));
    for (const name of ["Cancel the task", "Keep it"]) {
      expect(within(dialog).getByRole("button", { name })).toBeDisabled();
      await userEvent.click(within(dialog).getByRole("button", { name }));
    }
    await userEvent.keyboard("{Escape}");
    expect(dialog).toBeInTheDocument();
    expect(mocks.taskCancel).toHaveBeenCalledOnce();
    const asked = mocks.workNow.mock.calls.length;
    work({ needs_you: [item(1, "billing-api", { status: "needs_human" })] });
    end();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    // Read again at once, not with the next look three seconds later.
    expect(mocks.workNow.mock.calls.length).toBeGreaterThan(asked);
    expect(screen.queryByRole("article")).toBeNull();
  });

  it("leaves the prompt as it is sent while the task goes back", async () => {
    mocks.taskCheckpoints.mockResolvedValue([aCheckpoint("c1")]);
    work({ running: [item(1, "billing-api", { description: "Round the rate." })] });
    mocks.taskGoBack.mockReturnValue(new Promise(() => {}));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Checkpoints of BIL-1" }));
    const box = await screen.findByRole("textbox", { name: /edited prompt/ });
    expect(box).not.toHaveAttribute("readonly");
    await userEvent.click(screen.getByRole("button", { name: "Retry with this prompt" }));
    await waitFor(() => expect(box).toHaveAttribute("readonly"));
    await userEvent.type(box, " Half up.");
    expect(box).toHaveValue("Round the rate.");
  });

  it("forgets why it could not go back when another checkpoint is chosen", async () => {
    mocks.taskCheckpoints.mockResolvedValue([aCheckpoint("c1", { kind: "start" }), aCheckpoint("c2")]);
    work({ running: [item(1, "billing-api")] });
    mocks.taskGoBack.mockRejectedValue({ code: "git", message: "The files are locked.", details: null });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Checkpoints of BIL-1" }));
    await userEvent.click(await screen.findByRole("button", { name: "Roll back files to here" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("The files are locked.");
    await userEvent.click(screen.getByRole("radio", { name: /^Start of attempt/ }));
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("says that a check ends at once, and not a session", async () => {
    mocks.taskCheckpoints.mockResolvedValue([aCheckpoint("c1")]);
    work({ running: [item(1, "billing-api", { status: "verifying" })] });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Checkpoints of BIL-1" }));
    expect(await screen.findByRole("button", { name: "Roll back files to here" })).toHaveAccessibleDescription(/The check of its work ends at once\.$/);
  });

  it("counts no time in the pane of a paused task", async () => {
    useTaskRuns.getState().setProgress("t1", { attempt: 1, step: "working", activity: { kind: "thinking" } });
    useTaskRuns.getState().setProgress("t2", { attempt: 1, step: "working", activity: { kind: "thinking" } });
    work({ running: [item(2, "web-app")], paused: [item(1, "billing-api", { status: "paused" })] });
    show();
    expect(await screen.findByRole("article", { name: "BIL-2 live" })).toHaveTextContent(/\d+ s/);
    expect(screen.getByRole("article", { name: "BIL-1 live" })).not.toHaveTextContent(/\d+ s/);
  });

  it("says why a task was not resumed", async () => {
    work({ paused: [item(1, "billing-api", { status: "paused" })] });
    mocks.taskResume.mockRejectedValue(new Error("BIL-1 is not paused: it is done."));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Resume BIL-1" }));
    await waitFor(() => expect(toast.error).toHaveBeenCalledWith("BIL-1 does not go on", { description: "BIL-1 is not paused: it is done." }));
  });

  it("puts the panes of one project in the order of its plan, whatever runs", async () => {
    const at = (n: number, change: Partial<Task> = {}) => item(n, "web-app", { order: n, ...change });
    work({ running: [at(3), at(1)], paused: [at(2, { status: "paused" })] });
    show();
    const panes = await screen.findAllByRole("article");
    expect(panes.map((p) => p.getAttribute("aria-label"))).toEqual(["BIL-1 live", "BIL-2 live", "BIL-3 live"]);
  });
});
