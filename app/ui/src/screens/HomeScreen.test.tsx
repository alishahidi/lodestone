import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Task } from "@/bindings";
import { aProject, aRun, aSummary, aTask, aWorkspace } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { HomeScreen, homeSummary } from "./HomeScreen";

const mocks = vi.hoisted(() => ({ workspaceGet: vi.fn(), projectList: vi.fn(), projectCreate: vi.fn(), workNow: vi.fn() }));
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
    mocks.workNow.mockResolvedValue({ running: [], plans: [], needs_you: [], commits: [] });
  });

  it("shows what runs, what needs the user, and the latest commits", async () => {
    const item = (n: number, change: Partial<Task>) => ({ task: aTask(n, change), project: "billing-api", run: aRun(`r${n}`) });
    mocks.workNow.mockResolvedValue({
      running: [item(1, { status: "in_progress", attempts: 1 })],
      plans: [web.project],
      needs_you: [item(2, { status: "needs_human", status_reason: "Tests: 1 failed" })],
      commits: [item(3, { status: "done", commit_sha: "e41f0a93bc52" })],
    });
    show();
    const running = await screen.findByRole("link", { name: /BIL-1/ });
    expect(running).toHaveAttribute("href", "/p/p1/board?task=t1");
    expect(running).toHaveTextContent("billing-api, attempt 2");
    expect(running).toHaveTextContent("1.5k");
    expect(screen.getByRole("link", { name: "Open Live" })).toHaveAttribute("href", "/w/w1/live");
    const needs = screen.getByRole("region", { name: "Needs you" });
    expect(within(needs).getByRole("link", { name: "Review the plan of web-app" })).toHaveAttribute("href", "/p/p2/plan");
    expect(within(needs).getByRole("link", { name: "Open BIL-2" })).toHaveAttribute("href", "/p/p1/board?task=t2");
    expect(needs).toHaveTextContent("Tests: 1 failed");
    expect(screen.getByRole("link", { name: /e41f0a9/ })).toHaveTextContent("Task 3");
  });

  it("still lists the projects when what runs cannot be read", async () => {
    mocks.workNow.mockRejectedValue({ code: "storage", message: "The database is locked." });
    show();
    expect(await screen.findByRole("alert")).toHaveTextContent("The database is locked.");
    expect(screen.getByRole("table", { name: "Projects" })).toBeInTheDocument();
    expect(screen.queryByText(/will be listed here/)).toBeNull();
  });

  it("lists projects as a table or as tiles, and adds up usage", async () => {
    show();
    const table = await screen.findByRole("table", { name: "Projects" });
    expect(within(table).getByRole("link", { name: "billing-api" })).toHaveAttribute("href", "/p/p1");
    expect(within(table).getByText("31/48")).toBeInTheDocument();
    expect(screen.getByText("5.00M")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Tiles" }));
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.getByRole("progressbar", { name: "billing-api, tasks done" })).toHaveAttribute("aria-valuenow", "65");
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
    const work = { running: [], plans: [web.project], needs_you: [], commits: [] };
    expect(homeSummary([billing, web], work)).toBe("1 project running, 1 awaiting approval");
    expect(homeSummary([], undefined)).toBe("Nothing running");
    const finishing = { ...work, plans: [], running: [{ task: aTask(1), project: "web-app", run: null }] };
    expect(homeSummary([web], finishing)).toBe("1 task running");
  });
});
