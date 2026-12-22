import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Workspace } from "@/bindings";
import { renderWithProviders } from "@/test/render";
import { WorkspacesScreen } from "./WorkspacesScreen";

const ws = (id: string, name: string): Workspace => ({
  id,
  name,
  description: "",
  default_settings: {},
  created_at: 0,
  updated_at: 0,
});

const mocks = vi.hoisted(() => ({
  workspaceList: vi.fn(),
  workspaceCreate: vi.fn(),
  workspaceDelete: vi.fn(),
  workspaceUpdate: vi.fn(),
}));
vi.mock("@/bindings", () => ({ commands: mocks }));
vi.mock("sonner", () => ({ toast: { success: vi.fn(), error: vi.fn() } }));

describe("WorkspacesScreen", () => {
  beforeEach(() => vi.resetAllMocks());

  it("shows the empty state and creates a workspace", async () => {
    mocks.workspaceList.mockResolvedValueOnce([]).mockResolvedValue([ws("1", "Personal")]);
    mocks.workspaceCreate.mockResolvedValue(ws("1", "Personal"));
    renderWithProviders(<WorkspacesScreen />);

    expect(await screen.findByText("No workspaces yet")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Create your first workspace" }));
    await userEvent.type(screen.getByLabelText("Name"), "Personal");
    await userEvent.click(screen.getByRole("button", { name: "Create workspace" }));

    expect(mocks.workspaceCreate).toHaveBeenCalledWith("Personal", "");
    expect(await screen.findByRole("link", { name: "Personal" })).toBeInTheDocument();
  });

  it("asks before deleting", async () => {
    mocks.workspaceList.mockResolvedValue([ws("1", "Work")]);
    mocks.workspaceDelete.mockResolvedValue(null);
    renderWithProviders(<WorkspacesScreen />);

    await userEvent.click(await screen.findByRole("button", { name: "Delete Work" }));
    expect(mocks.workspaceDelete).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Delete workspace" }));
    await waitFor(() => expect(mocks.workspaceDelete).toHaveBeenCalledWith("1"));
  });

  it("shows a readable error", async () => {
    mocks.workspaceList.mockRejectedValue({ code: "storage", message: "Lodestone couldn't read its database.", details: "disk I/O" });
    renderWithProviders(<WorkspacesScreen />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Lodestone couldn't read its database.");
  });
});
