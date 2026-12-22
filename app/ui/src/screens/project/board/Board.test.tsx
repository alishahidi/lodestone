import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Milestone, Task } from "@/bindings";
import { aProject } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { Board } from "./Board";

const mocks = vi.hoisted(() => ({ taskBoard: vi.fn(), taskReorder: vi.fn() }));
const toast = vi.hoisted(() => ({ error: vi.fn() }));
vi.mock("sonner", () => ({ toast }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const milestone = (id: string, title: string, order: number): Milestone => ({
  id, title, order, project_id: "p1", goal: "", branch: "lodestone/x-7k2q", status: "todo", created_at: 0, updated_at: 0,
});
const task = (n: number, change: Partial<Task> = {}): Task => ({
  id: `t${n}`, key: `BIL-${n}`, project_id: "p1", milestone_id: "m1", title: `Task ${n}`, description: "", tags: [], size: "s",
  scope_paths: ["src/**"], context_files: [], acceptance_criteria: [], depends_on: [], token_estimate: 0, token_budget: 0,
  status: "todo", attempts: 0, order: n, created_at: 0, updated_at: Date.now(), ...change,
});
const board = (...tasks: Task[]) => ({ milestones: [milestone("m1", "Rates", 0), milestone("m2", "Reports", 1)], tasks });
const show = () => renderWithProviders(<Board project={aProject("p1", "w1", "billing-api")} />);
const column = (name: string) => screen.findByRole("region", { name });
const keysIn = (el: HTMLElement) => within(el).queryAllByText(/^BIL-\d+$/).map((k) => k.textContent);

describe("Project board", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.taskReorder.mockResolvedValue(null);
  });

  it("puts each task in the column of its status, with the counts", async () => {
    const hour = 3_600_000;
    mocks.taskBoard.mockResolvedValue(
      board(
        task(1, { status: "done", commit_sha: "e41f0a93bc52", attempts: 1 }),
        task(2, { status: "in_progress", attempts: 1 }),
        task(3, { status: "needs_human", updated_at: Date.now() - 2 * hour }),
        task(4, { status: "verifying" }),
        task(5, { status: "ready" }),
        task(6),
        task(7, { status: "blocked" }),
      ),
    );
    show();
    expect(await column("Done")).toHaveTextContent("e41f0a9, 1 attempt");
    expect(await column("In progress")).toHaveTextContent("BIL-2");
    expect(await column("In progress")).toHaveTextContent("attempt 2");
    expect(await column("Needs human")).toHaveTextContent("Waiting 2 h");
    expect(keysIn(await column("Verifying"))).toEqual(["BIL-4"]);
    expect(keysIn(await column("Ready"))).toEqual(["BIL-5"]);
    expect(keysIn(await column("To do"))).toEqual(["BIL-6"]);
    expect(screen.queryByText("BIL-7")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: /Blocked/ }));
    expect(keysIn(await column("Blocked"))).toEqual(["BIL-7"]);
    await userEvent.click(screen.getByRole("button", { name: "Hide" }));
    expect(screen.queryByText("BIL-7")).toBeNull();
  });

  it("shows the latest finished tasks first, and all of them when asked", async () => {
    mocks.taskBoard.mockResolvedValue(board(...[1, 2, 3, 4, 5, 6, 7].map((n) => task(n, { status: "done", updated_at: n }))));
    show();
    const done = await column("Done");
    expect(keysIn(done)).toEqual(["BIL-7", "BIL-6", "BIL-5", "BIL-4", "BIL-3"]);
    await userEvent.click(screen.getByRole("button", { name: "Show all 7" }));
    expect(keysIn(done)).toHaveLength(7);
  });

  it("changes the order with the keyboard, inside a milestone only", async () => {
    const all = board(task(1), task(2), task(3, { milestone_id: "m2" }), task(4, { milestone_id: "m2" }));
    mocks.taskBoard.mockResolvedValue(all);
    show();
    const rates = await screen.findByRole("list", { name: "To do in Rates" });
    const second = within(rates).getAllByRole("link")[1]!;
    expect(second).toHaveAccessibleDescription(/press Alt and an arrow key/);
    // The backend answers with the new order from now on.
    mocks.taskBoard.mockResolvedValue({ ...all, tasks: [all.tasks[1], all.tasks[0], all.tasks[2], all.tasks[3]] });
    fireEvent.keyDown(second, { key: "ArrowUp", altKey: true });
    await waitFor(() => expect(keysIn(rates)).toEqual(["BIL-2", "BIL-1"]));
    expect(mocks.taskReorder).toHaveBeenCalledExactlyOnceWith("p1", ["t2", "t1"]);
    expect(screen.getByText("BIL-2 is now 1 of 2.")).toBeInTheDocument();
    // The first of a milestone cannot go into the one before it.
    const reports = screen.getByRole("list", { name: "To do in Reports" });
    fireEvent.keyDown(within(reports).getAllByRole("link")[0]!, { key: "ArrowUp", altKey: true });
    fireEvent.keyDown(within(reports).getAllByRole("link")[0]!, { key: "ArrowDown" });
    expect(mocks.taskReorder).toHaveBeenCalledOnce();
  });

  it("goes back to the old order when the new one cannot be saved", async () => {
    mocks.taskBoard.mockResolvedValue(board(task(1), task(2)));
    mocks.taskReorder.mockRejectedValue({ code: "storage", message: "The disk is full.", details: null });
    show();
    const todo = await column("To do");
    fireEvent.keyDown(within(todo).getAllByRole("link")[0]!, { key: "ArrowDown", altKey: true });
    await waitFor(() => expect(toast.error).toHaveBeenCalledWith("The order was not saved. The disk is full."));
    await waitFor(() => expect(keysIn(todo)).toEqual(["BIL-1", "BIL-2"]));
  });

  it("says what to do when there is no task, and why it cannot load", async () => {
    mocks.taskBoard.mockResolvedValue({ milestones: [], tasks: [] });
    const { unmount } = show();
    expect(await screen.findByRole("link", { name: "Describe a change" })).toHaveAttribute("href", "/p/p1");
    unmount();
    mocks.taskBoard.mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
    show();
    expect(await screen.findByRole("alert")).toHaveTextContent("The database is locked.");
  });
});
