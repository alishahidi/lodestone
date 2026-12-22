import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { toast } from "sonner";
import type { Permission, Task } from "@/bindings";
import { aMessage, anAsk, aRun, aTask } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { useTaskRuns } from "@/stores/tasks";
import { LiveScreen } from "./LiveScreen";

const mocks = vi.hoisted(() => ({ workNow: vi.fn(), runLog: vi.fn(), permissionAnswer: vi.fn(), taskMessage: vi.fn() }));
vi.mock("sonner", () => ({ toast: { error: vi.fn() } }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const going = { exit_status: "running" as const, ended_at: null };
const item = (n: number, project: string, change: Partial<Task> = {}) => ({
  task: aTask(n, { status: "in_progress", project_id: project, ...change }),
  project,
  run: aRun(`r${n}`, going),
  unread: [],
});
const now = (...running: unknown[]) => mocks.workNow.mockResolvedValue({ running, plans: [], needs_you: [], commits: [], asks: [] });
const show = () => renderWithProviders(<LiveScreen />, { route: "/w/w1/live", path: "/w/:ws/live" });

describe("Live", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    useTaskRuns.setState({ runs: {} });
    const lines = [{ kind: "tool", tool: "Edit", call: "1", nested: false, text: "Rate.java" }];
    mocks.runLog.mockResolvedValue({ lines, next: 1, cut: false, more: false });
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
      now({ ...item(1, "billing-api"), unread: [aMessage(text)] }, item(2, "web-app"));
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

  /** The button, when it does something: right after a question appears it does not. */
  const ready = async (name: string) => {
    await waitFor(() => expect(screen.getByRole("button", { name })).not.toHaveAttribute("aria-disabled", "true"), { timeout: 2000 });
    return screen.getByRole("button", { name });
  };
  const asking = (...asks: Permission[]) =>
    mocks.workNow.mockResolvedValue({ running: [item(1, "billing-api"), item(2, "web-app")], plans: [], needs_you: [], commits: [], asks });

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
