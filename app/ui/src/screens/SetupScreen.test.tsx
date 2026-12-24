import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { aProject, aWorkspace, healthy, missing } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { SetupScreen } from "./SetupScreen";

const mocks = vi.hoisted(() => ({ healthCheck: vi.fn(), settingsSetClaudePath: vi.fn(), projectCreateFirst: vi.fn(), workspaceList: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks, tauriEvents: { dragEnter: { listen: () => Promise.resolve(() => undefined) }, dragLeave: { listen: () => Promise.resolve(() => undefined) }, dragDrop: { listen: () => Promise.resolve(() => undefined) } } }));

describe("SetupScreen", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.workspaceList.mockResolvedValue([]);
    mocks.settingsSetClaudePath.mockResolvedValue(null);
  });

  it("shows the install steps when Claude Code is missing, and none of systems that are not supported", async () => {
    mocks.healthCheck.mockResolvedValue(missing);
    renderWithProviders(<SetupScreen onDone={vi.fn()} onProject={vi.fn()} />);
    expect(await screen.findByText("Claude Code was not found on this computer.")).toHaveClass("st-failed");
    expect(screen.getByText(/install\.sh/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Windows" })).toBeNull();
  });

  it("saves a typed path when checking again", async () => {
    mocks.healthCheck.mockResolvedValue(missing);
    renderWithProviders(<SetupScreen onDone={vi.fn()} onProject={vi.fn()} />);
    await userEvent.type(await screen.findByLabelText(/Enter the path to claude/), "/opt/claude");
    await userEvent.click(screen.getByRole("button", { name: "Check again" }));
    expect(mocks.settingsSetClaudePath).toHaveBeenCalledWith("/opt/claude");
  });

  it("keeps Claude Code found when only the sign-in is missing", async () => {
    mocks.healthCheck.mockResolvedValue({
      ...healthy,
      ready: false,
      claude_auth: { logged_in: false, auth_method: null, subscription_type: null },
    });
    renderWithProviders(<SetupScreen onDone={vi.fn()} onProject={vi.fn()} />);
    expect(await screen.findByText(/found at/)).toHaveClass("st-done");
    expect(screen.getByText("Not signed in to Claude")).toHaveClass("st-failed");
    expect(screen.queryByLabelText(/Enter the path to claude/)).toBeNull();
  });

  it("leads a new user from the tools to a folder, which makes the workspace too", async () => {
    mocks.healthCheck.mockResolvedValue(healthy);
    const made = aProject("a", "1", "billing-api", "draft");
    mocks.projectCreateFirst.mockRejectedValueOnce({ code: "invalid", message: "Choose an existing folder for the project.", details: null });
    mocks.projectCreateFirst.mockResolvedValue(made);
    const onProject = vi.fn();
    renderWithProviders(<SetupScreen onDone={vi.fn()} onProject={onProject} />);
    await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
    expect(screen.getByRole("heading", { name: "Choose a folder" })).toHaveFocus();
    expect(screen.getByRole("listitem", { current: "step" })).toHaveTextContent("Choose a folder");
    await userEvent.type(screen.getByLabelText("Folder"), "/srv/billing-api{Enter}");
    expect(await screen.findByText("Choose an existing folder for the project.")).toBeInTheDocument();
    expect(screen.getByLabelText("Folder")).toHaveValue("/srv/billing-api");
    await userEvent.click(screen.getByRole("button", { name: "Add this project" }));
    await waitFor(() => expect(onProject).toHaveBeenCalledExactlyOnceWith(made));
  });

  it("shows no first start to somebody with a workspace, and importing a setup can be left out", async () => {
    mocks.workspaceList.mockResolvedValue([aWorkspace("1", "Acme")]);
    mocks.healthCheck.mockResolvedValue(healthy);
    const onDone = vi.fn();
    renderWithProviders(<SetupScreen onDone={onDone} onProject={vi.fn()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
    expect(screen.queryByRole("list", { name: "Setup steps" })).toBeNull();
    expect(screen.getByRole("heading", { name: "Bring an existing setup?" })).toHaveFocus();
    await userEvent.click(screen.getByRole("button", { name: "Back" }));
    await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
    await userEvent.click(screen.getByRole("button", { name: "Continue without importing" }));
    expect(onDone).toHaveBeenCalledExactlyOnceWith(null);
  });
});
