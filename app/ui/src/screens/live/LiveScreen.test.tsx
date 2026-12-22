import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Task } from "@/bindings";
import { anAsk, aRun, aTask } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { useTaskRuns } from "@/stores/tasks";
import { LiveScreen } from "./LiveScreen";

const mocks = vi.hoisted(() => ({ workNow: vi.fn(), runLog: vi.fn(), permissionAnswer: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const going = { exit_status: "running" as const, ended_at: null };
const item = (n: number, project: string, change: Partial<Task> = {}) => ({
  task: aTask(n, { status: "in_progress", project_id: project, ...change }),
  project,
  run: aRun(`r${n}`, going),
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

  it("shows what a session asks in its own pane, and answers it once", async () => {
    const work = { running: [item(1, "billing-api"), item(2, "web-app")], plans: [], needs_you: [], commits: [] };
    mocks.workNow.mockResolvedValue({ ...work, asks: [anAsk()] });
    show();
    const ask = await screen.findByRole("region", { name: "BIL-1 asks" });
    expect(screen.getByRole("article", { name: "BIL-1 live" })).toContainElement(ask);
    expect(ask).toHaveTextContent("Asks to run a command");
    expect(ask).toHaveTextContent("docker compose up -d");
    expect(ask).toHaveTextContent("It would work outside this folder.");
    mocks.permissionAnswer.mockRejectedValueOnce({ code: "invalid", message: "This question does not wait any more.", details: null });
    await userEvent.click(within(ask).getByRole("button", { name: "Deny" }));
    expect(await within(ask).findByRole("alert")).toHaveTextContent("does not wait any more");
    expect(mocks.permissionAnswer).toHaveBeenLastCalledWith("a1", false);
    mocks.permissionAnswer.mockResolvedValue(null);
    await userEvent.click(within(ask).getByRole("button", { name: "Allow once" }));
    expect(mocks.permissionAnswer).toHaveBeenLastCalledWith("a1", true);
    // Until the next look at the work, nothing can be answered twice.
    await waitFor(() => expect(screen.getByRole("article", { name: "BIL-1 live" })).toHaveFocus());
    expect(within(ask).getByRole("button", { name: "Deny" })).toBeDisabled();
    mocks.workNow.mockResolvedValue({ ...work, asks: [] });
    await waitFor(() => expect(screen.queryByRole("region", { name: "BIL-1 asks" })).toBeNull(), { timeout: 4000 });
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
