import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { aProject, aSummary, aWorkspace } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { WorkspacesScreen } from "./WorkspacesScreen";

const mocks = vi.hoisted(() => ({
  workspaceList: vi.fn(),
  workspaceCreate: vi.fn(),
  workspaceDelete: vi.fn(),
  workspaceUpdate: vi.fn(),
  projectList: vi.fn(),
}));
vi.mock("@/bindings", () => ({ commands: mocks }));

describe("WorkspacesScreen", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.projectList.mockResolvedValue([]);
  });

  it("shows the empty state and creates a workspace", async () => {
    mocks.workspaceList.mockResolvedValueOnce([]).mockResolvedValue([aWorkspace("1", "Acme Platform")]);
    mocks.workspaceCreate.mockResolvedValue(aWorkspace("1", "Acme Platform"));
    renderWithProviders(<WorkspacesScreen />);

    await userEvent.click(await screen.findByRole("button", { name: "Create a workspace" }));
    await userEvent.type(screen.getByLabelText("Name"), "Acme Platform");
    await userEvent.click(screen.getByRole("button", { name: "Create workspace" }));

    expect(mocks.workspaceCreate).toHaveBeenCalledWith("Acme Platform", "");
    expect(await screen.findByRole("link", { name: "Acme Platform" })).toBeInTheDocument();
  });

  it("adds up each workspace's projects", async () => {
    mocks.workspaceList.mockResolvedValue([aWorkspace("1", "Acme Platform"), aWorkspace("2", "Side projects")]);
    mocks.projectList.mockImplementation((id: string) =>
      Promise.resolve(
        id === "1"
          ? [
              aSummary(aProject("a", "1", "billing-api", "running"), { weighted_tokens: 2_000_000 }),
              aSummary(aProject("b", "1", "web-app", "running"), { weighted_tokens: 390_000 }),
            ]
          : [],
      ),
    );
    renderWithProviders(<WorkspacesScreen />);
    const row = (await screen.findByRole("link", { name: "Acme Platform" })).closest("tr") as HTMLElement;
    expect(await within(row).findByText("2 running")).toBeInTheDocument();
    expect(within(row).getByText("2.39M")).toBeInTheDocument();
    const idle = screen.getByRole("link", { name: "Side projects" }).closest("tr") as HTMLElement;
    expect(within(idle).getByText("idle")).toBeInTheDocument();
  });

  it("keeps the description when renaming", async () => {
    const w = { ...aWorkspace("1", "Acme"), description: "Shared budget" };
    mocks.workspaceList.mockResolvedValue([w]);
    mocks.workspaceUpdate.mockResolvedValue({ ...w, name: "Acme 2" });
    renderWithProviders(<WorkspacesScreen />);
    await userEvent.click(await screen.findByRole("button", { name: "Rename Acme" }));
    await userEvent.type(screen.getByLabelText("Name"), " 2{Enter}");
    expect(mocks.workspaceUpdate).toHaveBeenCalledWith("1", "Acme 2", "Shared budget");
  });

  it("deletes only after the name is typed", async () => {
    mocks.workspaceList.mockResolvedValue([aWorkspace("1", "Acme")]);
    mocks.workspaceDelete.mockResolvedValue(null);
    renderWithProviders(<WorkspacesScreen />);

    await userEvent.click(await screen.findByRole("button", { name: "Delete Acme" }));
    const confirm = screen.getByRole("button", { name: "Delete workspace" });
    await userEvent.type(screen.getByLabelText("Type Acme to confirm"), "Acm{Enter}");
    expect(confirm).toBeDisabled();
    expect(mocks.workspaceDelete).not.toHaveBeenCalled();
    await userEvent.type(screen.getByLabelText("Type Acme to confirm"), "e");
    await userEvent.click(confirm);
    await waitFor(() => expect(mocks.workspaceDelete).toHaveBeenCalledWith("1"));
  });

  it("shows a readable error", async () => {
    mocks.workspaceList.mockRejectedValue({ code: "storage", message: "Lodestone couldn't read its database.", details: "disk I/O" });
    renderWithProviders(<WorkspacesScreen />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Lodestone couldn't read its database.");
  });
});
