import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { healthy } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { AppSettingsScreen } from "./AppSettingsScreen";

const mocks = vi.hoisted(() => ({
  healthCheck: vi.fn(),
  settingsGetApp: vi.fn(),
  settingsSetTheme: vi.fn(),
  settingsSetClaudePath: vi.fn(),
}));
vi.mock("@/bindings", () => ({ commands: mocks }));

describe("AppSettingsScreen", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.healthCheck.mockResolvedValue(healthy);
    mocks.settingsGetApp.mockResolvedValue({ theme: "dark", data_dir: "/data/lodestone", claude_path: null });
    mocks.settingsSetTheme.mockResolvedValue(null);
    mocks.settingsSetClaudePath.mockResolvedValue(null);
  });

  it("shows and saves the theme", async () => {
    renderWithProviders(<AppSettingsScreen />);
    expect(await screen.findByRole("button", { name: "Dark" })).toHaveAttribute("aria-pressed", "true");
    await userEvent.click(screen.getByRole("button", { name: "Light" }));
    expect(mocks.settingsSetTheme).toHaveBeenCalledWith("light");
  });

  it("saves a typed path, and only checks again when it did not change", async () => {
    renderWithProviders(<AppSettingsScreen />);
    expect(await screen.findByText("Found automatically, version 2.1.353")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Check" }));
    await waitFor(() => expect(mocks.healthCheck).toHaveBeenCalledTimes(2));
    expect(mocks.settingsSetClaudePath).not.toHaveBeenCalled();

    await userEvent.type(screen.getByLabelText("Path to claude"), "/opt/claude");
    await waitFor(() => expect(screen.getByRole("button", { name: "Check" })).toBeEnabled());
    await userEvent.click(screen.getByRole("button", { name: "Check" }));
    expect(mocks.settingsSetClaudePath).toHaveBeenCalledWith("/opt/claude");
  });
});
