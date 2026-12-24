import { act, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Board, Milestone, Task } from "@/bindings";
import { aProject, aSummary, aTask } from "@/test/data";
import { choose } from "@/test/pick";
import { renderWithProviders } from "@/test/render";
import { BoardScreen } from "./BoardScreen";

const mocks = vi.hoisted(() => ({ projectList: vi.fn(), taskBoard: vi.fn(), taskReorder: vi.fn(), taskDetail: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const milestone = (id: string, title: string): Milestone => ({
  id, title, order: 0, project_id: "", goal: "", branch: "lodestone/x-7k2q", status: "todo", created_at: 0, updated_at: 0,
});
const web = (n: number, change: Partial<Task> = {}) => aTask(n, { id: `w${n}`, key: `WEB-${n}`, project_id: "p2", milestone_id: "m9", tags: ["ui"], ...change });

let boards: Record<string, Board>;
const show = (route = "/w/w1/board") => renderWithProviders(<BoardScreen />, { route, path: "/w/:ws/board" });
const column = (name: string) => screen.findByRole("region", { name });

describe("the workspace board when things go wrong", () => {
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


  const locked = { code: "storage", message: "The database is locked.", details: null };
  const broken = () => mocks.taskBoard.mockImplementation((id: string) => (id === "p2" ? Promise.reject(locked) : Promise.resolve(boards[id])));

  it("keeps the other projects, the filter and the focus while one is tried again", async () => {
    broken();
    show();
    await screen.findByRole("alert");
    await userEvent.type(screen.getByLabelText("Filter tasks"), "bil-1");
    mocks.taskBoard.mockImplementation((id: string) => (id === "p2" ? new Promise(() => {}) : Promise.resolve(boards[id])));
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    await act(() => new Promise((r) => setTimeout(r, 50)));
    expect(screen.queryByText("BIL-1")).toBeInTheDocument();
    expect(screen.getByLabelText("Filter tasks")).toHaveValue("bil-1");
  });

  it("keeps what is typed when work goes on in a project that cannot be read", async () => {
    broken();
    mocks.taskDetail.mockReturnValue(new Promise(() => {}));
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <MemoryRouter initialEntries={["/w/w1/board"]}>
          <Routes><Route path="/w/:ws/board" element={<BoardScreen />} /></Routes>
        </MemoryRouter>
      </QueryClientProvider>,
    );
    await screen.findByRole("alert");
    await userEvent.type(screen.getByLabelText("Filter tasks"), "bil-1");
    mocks.taskBoard.mockImplementation((id: string) => (id === "p2" ? new Promise((_, no) => setTimeout(() => no(locked), 50)) : Promise.resolve(boards[id])));
    // What useFollowWork does for every step of that project.
    await act(() => client.invalidateQueries({ queryKey: ["board", "p2"] }));
    await waitFor(() => expect(screen.queryByText("BIL-1")).toBeInTheDocument());
    expect(screen.getByLabelText("Filter tasks")).toHaveValue("bil-1");
  });

  it("does not say that nothing needs you when only the chosen project has nothing", async () => {
    boards.p2!.tasks.push(web(4, { status: "needs_human" }));
    show();
    await column("To do");
    await choose(screen.getByLabelText("Project"), "billing-api");
    expect(await column("Needs human")).not.toHaveTextContent("Nothing needs you.");
  });

  it("tells a screen reader how many tasks are left by the filter", async () => {
    show();
    await column("To do");
    await userEvent.type(screen.getByLabelText("Filter tasks"), "bil-1");
    expect(screen.getAllByRole("status").some((s) => s.textContent?.includes("1 of 6 tasks"))).toBe(true);
  });
});
