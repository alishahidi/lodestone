import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { healthy, missing } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { SetupScreen } from "./SetupScreen";

const mocks = vi.hoisted(() => ({ healthCheck: vi.fn(), settingsSetClaudePath: vi.fn(), workspaceList: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks }));

describe("SetupScreen", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.workspaceList.mockResolvedValue([]);
    mocks.settingsSetClaudePath.mockResolvedValue(null);
  });

  it("shows the install steps of this OS when Claude Code is missing, and of the others on request", async () => {
    mocks.healthCheck.mockResolvedValue(missing);
    renderWithProviders(<SetupScreen onReady={vi.fn()} />);
    expect(await screen.findByText("Claude Code was not found on this computer.")).toHaveClass("st-failed");
    expect(screen.getByRole("button", { name: "Linux" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText(/install\.sh/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();

    await userEvent.click(screen.getByRole("button", { name: "Windows" }));
    expect(screen.getByText(/install\.ps1/)).toBeInTheDocument();
  });

  it("saves a typed path when checking again", async () => {
    mocks.healthCheck.mockResolvedValue(missing);
    renderWithProviders(<SetupScreen onReady={vi.fn()} />);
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
    renderWithProviders(<SetupScreen onReady={vi.fn()} />);
    expect(await screen.findByText(/found at/)).toHaveClass("st-done");
    expect(screen.getByText("Not signed in to Claude")).toHaveClass("st-failed");
    expect(screen.queryByLabelText(/Enter the path to claude/)).toBeNull();
  });

  it("continues when everything is ready", async () => {
    mocks.healthCheck.mockResolvedValue(healthy);
    const onReady = vi.fn();
    renderWithProviders(<SetupScreen onReady={onReady} />);
    await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
    expect(onReady).toHaveBeenCalledOnce();
  });
});
