import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { anAsk, aProject, aSummary, aTask, healthy } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { ProjectScreen } from "./ProjectScreen";

const mocks = vi.hoisted(() => ({
  projectGet: vi.fn(),
  projectList: vi.fn(),
  activityList: vi.fn(),
  projectDelete: vi.fn(),
  projectUpdate: vi.fn(),
  healthCheck: vi.fn(),
  projectFoundCommands: vi.fn(), projectLastLook: vi.fn(),
  workNow: vi.fn(),
  attachList: vi.fn(),
  projectFilesLike: vi.fn(),
}));
vi.mock("@/bindings", () => ({ commands: mocks, tauriEvents: { dragEnter: { listen: () => Promise.resolve(() => undefined) }, dragLeave: { listen: () => Promise.resolve(() => undefined) }, dragDrop: { listen: () => Promise.resolve(() => undefined) } }, events: {} }));

const billing = aProject("p1", "w1", "billing-api", "running");
const nothing = { running: [], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], finished: [], asks: [] };
const show = (route: string) => renderWithProviders(<ProjectScreen />, { route, path: "/p/:id/:tab?" });

describe("ProjectScreen", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.attachList.mockResolvedValue([]);
    mocks.projectFilesLike.mockResolvedValue([]);
    mocks.projectGet.mockResolvedValue(billing);
    mocks.projectList.mockResolvedValue([aSummary(billing, { tasks_done: 31, tasks_total: 48, weighted_tokens: 4_820_000 })]);
    mocks.activityList.mockResolvedValue([]);
    mocks.healthCheck.mockResolvedValue(healthy);
    mocks.projectLastLook.mockResolvedValue(null);
    mocks.projectFoundCommands.mockResolvedValue({ build: [], test: [], lint: [], contract: [], setup: [] });
    mocks.workNow.mockResolvedValue(nothing);
  });

  it("says on every tab what needs the user in this project, and only in this one", async () => {
    const item = (n: number, project_id: string) => ({ task: aTask(n, { project_id, status: "needs_human", status_reason: "Tests: 1 failed" }), project: "x", circles: null });
    const plan = { project_id: "p1", project: "billing-api", branch: "lodestone/rates", since: 5, is_seen: true, request_id: null };
    mocks.workNow.mockResolvedValue({ ...nothing, needs_you: [item(1, "p1"), item(2, "p2")], finished: [plan], asks: [anAsk({ project_id: "p2" })] });
    for (const tab of ["overview", "board", "graph", "budget", "library", "reports", "settings", "plan"]) {
      const { unmount } = show(`/p/p1/${tab}`);
      const band = await screen.findByRole("region", { name: "Needs you" });
      expect(within(band).getByRole("region", { name: "BIL-1 needs you" })).toHaveTextContent("Tests: 1 failed");
      expect(band).not.toHaveTextContent("BIL-2");
      expect(within(band).queryByRole("region", { name: /asks$/ })).toBeNull();
      // The Plan tab is the place that this leads to.
      expect(within(band).queryAllByRole("link", { name: /finished plan/ })).toHaveLength(tab === "plan" ? 0 : 1);
      unmount();
    }
  });

  it("says on the Plan tab that a request without a plan is finished", async () => {
    const plan = { project_id: "p1", project: "billing-api", branch: "lodestone/rates", since: 5, is_seen: true, request_id: "t7" };
    mocks.workNow.mockResolvedValue({ ...nothing, finished: [plan] });
    show("/p/p1/plan");
    expect(await screen.findByRole("link", { name: "Look at the finished request of billing-api" })).toBeInTheDocument();
  });

  it("says when it cannot be read what needs the user", async () => {
    mocks.workNow.mockRejectedValue({ code: "storage", message: "The database is locked.", details: null });
    show("/p/p1");
    expect(await screen.findByText("Could not read what needs you")).toBeInTheDocument();
  });

  it("shows the header, the numbers and a composer", async () => {
    show("/p/p1");
    expect(await screen.findByRole("heading", { name: "billing-api" })).toBeInTheDocument();
    expect(await screen.findByText("31 of 48")).toBeInTheDocument();
    expect(screen.getByText("4.82M")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: /What do you want to build/ })).toBeEnabled();
    expect(await screen.findByText("Nothing has happened here yet.")).toBeInTheDocument();
  });

  it("edits the task prefix, and says why one is refused", async () => {
    mocks.projectUpdate.mockRejectedValueOnce({ code: "invalid", message: "web-app already uses WEB.", details: null });
    mocks.projectUpdate.mockResolvedValueOnce({ ...billing, key_prefix: "PAY" });
    show("/p/p1/settings");
    await userEvent.click(await screen.findByRole("button", { name: "Edit project" }));
    const prefix = screen.getByLabelText("Task prefix");
    expect(prefix).toHaveValue("BIL");
    await userEvent.clear(prefix);
    const save = screen.getByRole("button", { name: "Save" });
    expect(save).toBeDisabled();
    await userEvent.type(prefix, "web");
    await userEvent.click(save);
    expect(await screen.findByRole("alert")).toHaveTextContent("web-app already uses WEB.");
    expect(prefix).toHaveAccessibleDescription(/web-app already uses WEB/);
    await userEvent.clear(prefix);
    await userEvent.type(prefix, "pay");
    await userEvent.click(save);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(mocks.projectUpdate).toHaveBeenLastCalledWith("p1", "billing-api", "", "PAY");
  });

  it("deletes only after the name is typed", async () => {
    mocks.projectDelete.mockResolvedValue(null);
    show("/p/p1/settings");
    await userEvent.click(await screen.findByRole("button", { name: "Delete project" }));
    const confirm = screen.getByRole("button", { name: "Delete project" });
    expect(confirm).toBeDisabled();
    await userEvent.type(screen.getByLabelText("Type billing-api to confirm"), "billing-api");
    await userEvent.click(confirm);
    await waitFor(() => expect(mocks.projectDelete).toHaveBeenCalledWith("p1"));
  });
});
