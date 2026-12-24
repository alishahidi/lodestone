import { act, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Task } from "@/bindings";
import { aBudget, anAsk, aProject, aRun, aSummary, aTask, aWorkspace } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { useLater } from "@/stores/later";
import { useTaskRuns } from "@/stores/tasks";
import { HomeScreen, homeSummary } from "./HomeScreen";

const mocks = vi.hoisted(() => ({ workspaceGet: vi.fn(), projectList: vi.fn(), projectCreate: vi.fn(), workNow: vi.fn(), budgetWorkspace: vi.fn(), changeList: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const billing = aSummary(aProject("p1", "w1", "billing-api", "running"), {
  tasks_done: 31,
  tasks_total: 48,
  weighted_tokens: 4_820_000,
});
const web = aSummary(aProject("p2", "w1", "web-app", "draft"), { weighted_tokens: 180_000 });
const show = () => renderWithProviders(<HomeScreen />, { route: "/w/w1", path: "/w/:ws" });

describe("HomeScreen", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.workspaceGet.mockResolvedValue(aWorkspace("w1", "Acme Platform"));
    mocks.projectList.mockResolvedValue([billing, web]);
    mocks.budgetWorkspace.mockResolvedValue(aBudget());
    mocks.changeList.mockResolvedValue([]);
    mocks.workNow.mockResolvedValue({ running: [], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], finished: [], asks: [] });
  });

  it("shows what runs, what needs the user, and the latest commits", async () => {
    const item = (n: number, change: Partial<Task>) => ({ task: aTask(n, change), project: "billing-api", run: aRun(`r${n}`) });
    mocks.workNow.mockResolvedValue({
      running: [item(1, { status: "in_progress", attempts: 1 })],
      plans: [{ id: web.project.id, name: web.project.name, since: 1 }],
      needs_you: [item(2, { status: "needs_human", status_reason: "Tests: 1 failed" })],
      commits: [item(3, { status: "done", commit_sha: "e41f0a93bc52" })],
      ended: [], finished: [],
      asks: [anAsk()],
    });
    show();
    const running = await screen.findByRole("link", { name: /^BIL-1/ });
    expect(running).toHaveAttribute("href", "/p/p1/board?task=t1");
    expect(running).toHaveTextContent("billing-api, attempt 2");
    expect(running).toHaveTextContent("1.5k");
    expect(screen.getByRole("link", { name: "Open Live" })).toHaveAttribute("href", "/w/w1/live");
    const needs = screen.getByRole("region", { name: "Needs you" });
    expect(within(needs).getByRole("link", { name: "Review the plan of web-app" })).toHaveAttribute("href", "/p/p2/plan");
    expect(within(needs).getByRole("link", { name: "Open BIL-2" })).toHaveAttribute("href", "/p/p1/board?task=t2");
    expect(needs).toHaveTextContent("Tests: 1 failed");
    expect(needs).toHaveTextContent("BIL-1 asks to run a command");
    expect(needs).toHaveTextContent("docker compose up -d");
    expect(within(needs).getByRole("link", { name: "Answer BIL-1: docker compose up -d" })).toHaveAttribute("href", "/p/p1/board?task=t1");
    expect(screen.getByRole("link", { name: /e41f0a9/ })).toHaveTextContent("Task 3");
  });

  it("keeps a finished plan in the list after Not now, but does not count it", async () => {
    const plan = { project_id: "p1", project: "billing-api", branch: "lodestone/rates", since: 5, is_seen: true, request_id: null };
    mocks.workNow.mockResolvedValue({ running: [], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], finished: [plan], asks: [] });
    show();
    const needs = await screen.findByRole("region", { name: /^Needs you/ });
    expect(await within(needs).findByRole("link", { name: "Look at the finished plan of billing-api" })).toHaveAttribute("href", "/p/p1/plan");
    expect(needs).toHaveTextContent(/Needs you\s*1/);
    act(() => useLater.getState().sayLater("p1 lodestone/rates 5"));
    expect(needs).not.toHaveTextContent(/Needs you\s*1/);
    expect(needs).toHaveTextContent("billing-api, not now");
    act(() => useLater.setState({ plans: [] }));
  });

  it("counts no time and says no step for a task that is paused", async () => {
    useTaskRuns.setState({ runs: { t1: { attempt: 1, step: "working", startedAt: Date.now() - 125_000, activity: { kind: "reading", file: "Rate.java" } } } });
    const paused = { task: aTask(1, { status: "paused" }), project: "billing-api", run: aRun("r1", { exit_status: "paused" }) };
    mocks.workNow.mockResolvedValue({ running: [], paused: [paused], with_you: [], plans: [], needs_you: [], commits: [], ended: [], finished: [], asks: [] });
    show();
    const row = await screen.findByRole("link", { name: /^BIL-1/ });
    expect(row).toHaveTextContent("paused");
    expect(row).not.toHaveTextContent(/2 min|reading Rate\.java/);
  });

  it("offers a workspace task as soon as there are two projects", async () => {
    show();
    expect(await screen.findByRole("link", { name: "New workspace task" })).toHaveAttribute("href", "/w/w1/changes/new");
    mocks.projectList.mockResolvedValue([billing]);
    document.body.innerHTML = "";
    show();
    expect(await screen.findByRole("button", { name: "Add project" })).toBeVisible();
    expect(screen.queryByRole("link", { name: "New workspace task" })).toBeNull();
  });

  it("still lists the projects when what runs cannot be read", async () => {
    mocks.workNow.mockRejectedValue({ code: "storage", message: "The database is locked." });
    show();
    expect(await screen.findByRole("alert")).toHaveTextContent("The database is locked.");
    expect(screen.getByRole("table", { name: "Projects" })).toBeInTheDocument();
    expect(screen.queryByText(/will be listed here/)).toBeNull();
  });

  it("lists projects as a table or as tiles", async () => {
    show();
    const table = await screen.findByRole("table", { name: "Projects" });
    expect(within(table).getByRole("link", { name: "billing-api" })).toHaveAttribute("href", "/p/p1");
    expect(within(table).getByText("31/48")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Tiles" }));
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.getByRole("progressbar", { name: "billing-api, tasks done" })).toHaveAttribute("aria-valuenow", "65");
  });

  it("shows today and this month against their limits", async () => {
    const { unmount } = show();
    const budget = await screen.findByRole("region", { name: "Budget" });
    expect(await within(budget).findByText(/150k/)).toHaveTextContent("150k, no limit");
    expect(within(budget).getByText("No budget is set.")).toBeInTheDocument();
    expect(within(budget).getByRole("link", { name: "Details" })).toHaveAttribute("href", "/w/w1/budget");
    unmount();

    const base = aBudget();
    const limit = { scope: "daily" as const, used: 150_000, limit: 200_000, percent: 75, level: "warn" as const };
    const limits = base.limits.map((l) => (l.scope === "daily" ? { ...l, limit } : l));
    mocks.budgetWorkspace.mockResolvedValue({ ...base, limits });
    show();
    expect(await screen.findByRole("meter", { name: "Today, budget used" })).toHaveAttribute("aria-valuenow", "75");
    expect(screen.getByText("Marks show warn at 70% and pause at 90%.")).toBeInTheDocument();
  });

  it("offers to add the first project, and sends what was typed", async () => {
    mocks.projectList.mockResolvedValue([]);
    mocks.projectCreate.mockRejectedValue({ code: "invalid", message: "Choose an existing folder for the project." });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Add a project" }));
    const submit = screen.getByRole("button", { name: "Add project" });
    expect(submit).toBeDisabled();
    await userEvent.type(screen.getByLabelText("Folder"), "/nope");
    await userEvent.click(submit);
    expect(mocks.projectCreate).toHaveBeenCalledWith({ workspace_id: "w1", name: "", root_path: "/nope", stack_hint: "" });
    expect(await screen.findByRole("alert")).toHaveTextContent("Choose an existing folder");
  });

  it("shows a readable error", async () => {
    mocks.projectList.mockRejectedValue({ code: "storage", message: "The database is locked." });
    show();
    expect(await screen.findByRole("alert")).toHaveTextContent("The database is locked.");
  });
});

describe("homeSummary", () => {
  it("counts projects that run or wait", () => {
    const work = { running: [], paused: [], with_you: [], plans: [{ id: web.project.id, name: web.project.name, since: 1 }], needs_you: [], commits: [], ended: [], finished: [], asks: [] };
    expect(homeSummary([billing, web], work)).toBe("1 project running, 1 awaiting approval");
    expect(homeSummary([billing], { ...work, asks: [anAsk()] })).toBe("1 project running, 1 question for you, 1 awaiting approval");
    expect(homeSummary([], undefined)).toBe("Nothing running");
    const finishing = { ...work, plans: [], running: [{ task: aTask(1), project: "web-app", run: null, over_estimate: false, reviews: [], unread: [], pausing: false, cancelling: false }] };
    expect(homeSummary([web], finishing)).toBe("1 task running");
  });
});
