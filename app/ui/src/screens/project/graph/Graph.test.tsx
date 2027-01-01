import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Task } from "@/bindings";
import { aProject, aTask as task } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { Board } from "../../board/BoardScreen";

const mocks = vi.hoisted(() => ({ taskBoard: vi.fn(), taskCriticalPath: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const show = () => renderWithProviders(<Board project={aProject("p1", "w1", "billing-api")} tab="graph" />, { route: "/p/p1/graph", path: "/p/:id/:tab" });
const has = (...tasks: Task[]) => mocks.taskBoard.mockResolvedValue({ milestones: [], over_estimate: [], tasks });
const names = async () => within(await screen.findByRole("region", { name: "Task dependencies" })).getAllByRole("link").map((l) => l.getAttribute("aria-label"));

describe("Project graph", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.taskCriticalPath.mockResolvedValue({ tasks: [], tokens: 0 });
  });

  it("says in words what the lines show", async () => {
    has(task(1, { status: "in_progress" }), task(2, { depends_on: ["t1"], title: "Use `Money`" }), task(3, { depends_on: ["t1"] }));
    mocks.taskCriticalPath.mockResolvedValue({ tasks: ["t1", "t2"], tokens: 310_000 });
    show();
    expect(await names()).toEqual([
      "BIL-1, Task 1, in progress; BIL-2, BIL-3 wait for it; on the critical path",
      "BIL-2, Use Money, todo; needs BIL-1; on the critical path",
      "BIL-3, Task 3, todo; needs BIL-1",
    ]);
    expect(screen.getByText("Critical path: 2 tasks, about 310k tokens left")).toBeVisible();
    expect(screen.queryByText(/dashed line/)).toBeNull();
    expect(screen.getByRole("link", { name: /^BIL-3/ })).toHaveAttribute("href", "/p/p1/graph?task=t3");
  });

  it("explains a step that only a milestone makes", async () => {
    has(task(1), task(2));
    mocks.taskCriticalPath.mockResolvedValue({ tasks: ["t1", "t2"], tokens: 0 });
    show();
    expect(await screen.findByText(/dashed line/)).toBeVisible();
    expect(screen.getByText("Critical path: 2 tasks")).toBeVisible();
  });

  it("hides what is finished and needed by nobody, until it is asked for", async () => {
    has(task(1, { status: "done" }), task(2, { status: "done" }), task(3, { depends_on: ["t2"] }));
    show();
    expect(await names()).toHaveLength(2);
    await userEvent.click(screen.getByRole("button", { name: "Show 1 finished" }));
    expect(await names()).toHaveLength(3);
    await userEvent.click(screen.getByRole("button", { name: "Hide 1 finished" }));
    expect(await names()).toHaveLength(2);
  });

  it("shows everything when nothing is left", async () => {
    has(task(1, { status: "done" }), task(2, { status: "skipped" }));
    show();
    expect(await names()).toHaveLength(2);
    expect(screen.getByText("Nothing is left to do.")).toBeVisible();
    expect(screen.queryByRole("button", { name: /finished/ })).toBeNull();
  });

  it("leads to the box when there is no task, and tries again after an error", async () => {
    has();
    const { unmount } = show();
    expect(await screen.findByRole("link", { name: "Describe a change" })).toHaveAttribute("href", "/p/p1");
    unmount();
    has(task(1));
    mocks.taskCriticalPath.mockRejectedValueOnce({ code: "storage", message: "The database is locked.", details: null });
    show();
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not load the graph");
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await names()).toHaveLength(1);
  });
});
