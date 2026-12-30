import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Milestone } from "@/bindings";
import { aProject, aTask as task } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { Board } from "../../board/BoardScreen";

const mocks = vi.hoisted(() => ({ taskBoard: vi.fn(), taskTimes: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const milestone = (id: string, title: string, order: number): Milestone => ({
  id, title, order, project_id: "p1", goal: "", branch: "lodestone/x-7k2q", status: "todo", created_at: 0, updated_at: 0,
});
const milestones = [milestone("m1", "Rates", 0), milestone("m2", "Reports", 1)];
const show = () => renderWithProviders(<Board project={aProject("p1", "w1", "billing-api")} tab="roadmap" />, { route: "/p/p1/roadmap", path: "/p/:id/:tab" });
const at = (d: number, h = 0) => new Date(2025, 11, d, h).getTime();

describe("Project roadmap", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.taskTimes.mockResolvedValue([]);
  });

  it("says when each milestone was worked on, and which did not start", async () => {
    mocks.taskBoard.mockResolvedValue({ milestones, over_estimate: [], tasks: [task(1, { status: "done" }), task(2, { status: "ready" }), task(3, { milestone_id: "m2" })] });
    mocks.taskTimes.mockResolvedValue([{ task_id: "t1", from: at(1), until: at(12) }]);
    show();
    const rows = within(await screen.findByRole("region", { name: "Timeline" })).getAllByRole("listitem");
    expect(rows.map((r) => r.textContent)).toEqual(["in progressRates1 Dec 2025 to 12 Dec 2025", "todoReportsNot started"]);
    expect(screen.getByRole("region", { name: "Rates" })).toHaveTextContent("1 of 2");
    expect(screen.getByRole("region", { name: "Reports" })).toHaveTextContent("Not started");
  });

  it("draws no timeline before the first run", async () => {
    mocks.taskBoard.mockResolvedValue({ milestones, over_estimate: [], tasks: [task(1)] });
    show();
    expect(await screen.findByText(/Nothing was worked on yet/)).toBeVisible();
    expect(screen.queryByRole("region", { name: "Timeline" })).toBeNull();
    expect(screen.getByRole("region", { name: "Rates" })).toHaveTextContent("BIL-1");
  });

  it("shows what is left first, and the rest when asked", async () => {
    const tasks = [1, 2, 3, 4, 5, 6].map((n) => task(n, { status: n < 4 ? "done" : "todo" }));
    mocks.taskBoard.mockResolvedValue({ milestones, over_estimate: [], tasks });
    show();
    const keys = () => within(screen.getByRole("region", { name: "Rates" })).getAllByRole("link").map((a) => a.querySelector("b")?.textContent);
    await screen.findByText("BIL-4");
    expect(keys()).toEqual(["BIL-4", "BIL-5", "BIL-6", "BIL-1"]);
    await userEvent.click(screen.getByRole("button", { name: "Show 2 more" }));
    expect(keys()).toHaveLength(6);
    await userEvent.click(screen.getByRole("button", { name: "Show fewer" }));
    expect(keys()).toHaveLength(4);
    expect(screen.getByRole("link", { name: /BIL-5/ })).toHaveAttribute("href", "/p/p1/roadmap?task=t5");
  });

  it("leads to the box when there is nothing, and offers to try again after an error", async () => {
    mocks.taskBoard.mockResolvedValue({ milestones: [], over_estimate: [], tasks: [] });
    const { unmount } = show();
    expect(await screen.findByRole("link", { name: "Describe a change" })).toHaveAttribute("href", "/p/p1");
    unmount();
    mocks.taskBoard.mockResolvedValue({ milestones, over_estimate: [], tasks: [task(1)] });
    mocks.taskTimes.mockRejectedValueOnce({ code: "storage", message: "The database is locked.", details: null });
    show();
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not load the roadmap");
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("BIL-1")).toBeVisible();
  });
});
