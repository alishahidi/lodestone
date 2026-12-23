import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { aProject, aSummary, healthy } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { ProjectScreen } from "./ProjectScreen";

const mocks = vi.hoisted(() => ({
  projectGet: vi.fn(),
  projectList: vi.fn(),
  activityList: vi.fn(),
  projectDelete: vi.fn(),
  projectUpdate: vi.fn(),
  healthCheck: vi.fn(),
  projectFoundCommands: vi.fn(),
}));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const billing = aProject("p1", "w1", "billing-api", "running");
const show = (route: string) => renderWithProviders(<ProjectScreen />, { route, path: "/p/:id/:tab?" });

describe("ProjectScreen", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.projectGet.mockResolvedValue(billing);
    mocks.projectList.mockResolvedValue([aSummary(billing, { tasks_done: 31, tasks_total: 48, weighted_tokens: 4_820_000 })]);
    mocks.activityList.mockResolvedValue([]);
    mocks.healthCheck.mockResolvedValue(healthy);
    mocks.projectFoundCommands.mockResolvedValue({ build: [], test: [], lint: [], contract: [] });
  });

  it("shows the header, the numbers and a composer", async () => {
    show("/p/p1");
    expect(await screen.findByRole("heading", { name: "billing-api" })).toBeInTheDocument();
    expect(await screen.findByText("31 of 48")).toBeInTheDocument();
    expect(screen.getByText("4.82M")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: /What do you want to build/ })).toBeEnabled();
    expect(await screen.findByText("Nothing has happened here yet.")).toBeInTheDocument();
  });

  it("says when a tab is not built", async () => {
    show("/p/p1/reports");
    expect(await screen.findByRole("tab", { name: "Reports" })).toHaveAttribute("aria-selected", "true");
    expect(screen.getByText("Reports is not built yet.")).toBeInTheDocument();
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
