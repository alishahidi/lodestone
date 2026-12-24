import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Board, Milestone, Task } from "@/bindings";
import { aProject, aSummary, aTask } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { BoardScreen } from "./BoardScreen";

const mocks = vi.hoisted(() => ({ projectList: vi.fn(), taskBoard: vi.fn(), taskReorder: vi.fn(), taskDetail: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const milestone = (id: string, title: string): Milestone => ({
  id, title, order: 0, project_id: "", goal: "", branch: "lodestone/x-7k2q", in_folder: false, status: "todo", created_at: 0, updated_at: 0,
});
const web = (n: number, change: Partial<Task> = {}) => aTask(n, { id: `w${n}`, key: `WEB-${n}`, project_id: "p2", milestone_id: "m9", tags: ["ui"], ...change });

let boards: Record<string, Board>;
const show = (route = "/w/w1/board") => renderWithProviders(<BoardScreen />, { route, path: "/w/:ws/board" });
const column = (name: string) => screen.findByRole("region", { name });
const keysIn = (el: HTMLElement) => within(el).queryAllByText(/^(BIL|WEB)-\d+$/).map((k) => k.textContent);

describe("Workspace board", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    boards = {
      p1: { milestones: [milestone("m1", "Rates")], over_estimate: [], tasks: [aTask(1), aTask(2), aTask(3, { status: "done", updated_at: 5 })] },
      p2: { milestones: [milestone("m9", "Table")], over_estimate: ["w2"], tasks: [web(1), web(2, { status: "verifying" }), web(3, { status: "done", updated_at: 9 })] },
      p3: { milestones: [], over_estimate: [], tasks: [] },
    };
    mocks.projectList.mockResolvedValue([
      aSummary(aProject("p1", "w1", "billing-api")),
      aSummary(aProject("p2", "w1", "web-app")),
      aSummary(aProject("p3", "w1", "docs-site")),
    ]);
    mocks.taskBoard.mockImplementation((id: string) => Promise.resolve(boards[id]));
    mocks.taskReorder.mockResolvedValue(null);
  });

  it("shows the tasks of every project in one board", async () => {
    show();
    expect(keysIn(await column("To do"))).toEqual(["BIL-1", "BIL-2", "WEB-1"]);
    expect(screen.getByText("6 tasks in 2 projects")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "billing-api, Rates" })).toBeInTheDocument();
    expect(await column("Verifying")).toHaveTextContent("Far over its estimate");
    // The latest first, whatever project it is of.
    expect(keysIn(await column("Done"))).toEqual(["WEB-3", "BIL-3"]);
    expect(screen.getByRole("link", { name: /WEB-1/ })).toHaveAttribute("href", "/w/w1/board?task=w1");
  });

  it("shows one project, or the tasks that match some words", async () => {
    show();
    await column("To do");
    await userEvent.selectOptions(screen.getByLabelText("Project"), "web-app");
    expect(keysIn(await column("To do"))).toEqual(["WEB-1"]);
    expect(screen.getByText("3 of 6 tasks")).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText("Project"), "All projects");
    await userEvent.type(screen.getByLabelText("Filter tasks"), "bil-2");
    expect(keysIn(await column("To do"))).toEqual(["BIL-2"]);
    // Something is verified: the words only hide it.
    expect(await column("Verifying")).toHaveTextContent("None match.");
    await userEvent.type(screen.getByLabelText("Filter tasks"), "99");
    expect(screen.getByText("No task matches that filter.")).toBeInTheDocument();
  });

  it("changes the order inside one project, but not while words hide some tasks", async () => {
    show();
    const rates = await screen.findByRole("list", { name: "To do in billing-api, Rates" });
    fireEvent.keyDown(within(rates).getAllByRole("link")[1]!, { key: "ArrowDown", altKey: true });
    expect(mocks.taskReorder).not.toHaveBeenCalled();
    fireEvent.keyDown(within(rates).getAllByRole("link")[1]!, { key: "ArrowUp", altKey: true });
    await waitFor(() => expect(mocks.taskReorder).toHaveBeenCalledExactlyOnceWith("p1", ["t2", "t1"]));
    await userEvent.type(screen.getByLabelText("Filter tasks"), "task");
    expect(screen.queryByRole("list", { name: /To do in/ })).toBeNull();
    expect(within(await column("To do")).getAllByRole("link")[0]).not.toHaveAccessibleDescription();
  });

  it("opens a task over the board, also one that the filter hides", async () => {
    mocks.taskDetail.mockReturnValue(new Promise(() => {}));
    show("/w/w1/board?task=w1");
    expect(await screen.findByRole("dialog", { name: "Task 1" })).toHaveTextContent("WEB-1");
  });

  it("says which project is missing, and shows the others", async () => {
    const locked = { code: "storage", message: "The database is locked.", details: null };
    mocks.taskBoard.mockImplementation((id: string) => (id === "p2" ? Promise.reject(locked) : Promise.resolve(boards[id])));
    show();
    expect(await screen.findByRole("alert")).toHaveTextContent("The tasks of web-app are missing here. The database is locked.");
    expect(keysIn(await column("To do"))).toEqual(["BIL-1", "BIL-2"]);
    mocks.taskBoard.mockImplementation((id: string) => Promise.resolve(boards[id]));
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    expect(keysIn(await column("To do"))).toEqual(["BIL-1", "BIL-2", "WEB-1"]);
  });

  it("says why nothing can be shown, and what to do without tasks or projects", async () => {
    mocks.taskBoard.mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
    const first = show();
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not load the board");
    first.unmount();
    mocks.taskBoard.mockResolvedValue({ milestones: [], tasks: [], over_estimate: [] });
    const second = show();
    expect(await screen.findByText(/^No tasks yet/)).toBeInTheDocument();
    second.unmount();
    mocks.projectList.mockResolvedValue([]);
    show();
    expect(await screen.findByText(/^No projects in this workspace yet/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Open projects" })).toHaveAttribute("href", "/w/w1/projects");
  });
});
