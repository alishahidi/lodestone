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
  notificationSettings: vi.fn(),
  notificationSet: vi.fn(),
  notificationTry: vi.fn(),
  updatesLook: vi.fn(),
}));
const sonner = vi.hoisted(() => ({ toast: { error: vi.fn() } }));
vi.mock("sonner", () => sonner);
vi.mock("@/bindings", () => ({ commands: mocks }));

describe("AppSettingsScreen", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.healthCheck.mockResolvedValue(healthy);
    mocks.settingsGetApp.mockResolvedValue({ theme: "dark", data_dir: "/data/lodestone", claude_path: null, go_on_after_limit: false, open_with: { editor: "", terminal: "", files: "" } });
    mocks.updatesLook.mockResolvedValue({ on: true, release: null, skipped: false, command: null, asked_at: 0, problem: null });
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

  it("keeps a path that is not saved while another part is open", async () => {
    renderWithProviders(<AppSettingsScreen />, { route: "/settings?part=claude", path: "/settings" });
    await userEvent.type(await screen.findByLabelText("Path to claude"), "/opt/cl");
    await userEvent.click(screen.getByRole("link", { name: "Look" }));
    expect(screen.getByLabelText("Path to claude")).not.toBeVisible();
    await userEvent.click(screen.getByRole("link", { name: "Claude Code" }));
    expect(screen.getByLabelText("Path to claude")).toHaveValue("/opt/cl");
  });

  describe("desktop notifications", () => {
    beforeEach(() => {
      let on = true;
      mocks.notificationSettings.mockImplementation(async () => ({ on, possible: true }));
      mocks.notificationSet.mockImplementation(async (to: boolean) => ((on = to), null));
      mocks.notificationTry.mockResolvedValue(null);
    });
    const row = () => screen.findByRole("button", { name: "Desktop notifications" });

    it("are switched off and on", async () => {
      renderWithProviders(<AppSettingsScreen />);
      expect(await row()).toHaveAttribute("aria-pressed", "true");
      await userEvent.click(await row());
      expect(mocks.notificationSet).toHaveBeenCalledWith(false);
      await waitFor(async () => expect(await row()).toHaveAttribute("aria-pressed", "false"));
    });

    it("say it when the switch was not saved", async () => {
      mocks.notificationSet.mockRejectedValue({ code: "storage", message: "database is locked", details: null });
      renderWithProviders(<AppSettingsScreen />);
      await userEvent.click(await row());
      expect(await screen.findByRole("alert")).toHaveTextContent("database is locked");
      expect(await row()).toHaveAttribute("aria-pressed", "true");
    });

    it("can be tried, and say what went wrong", async () => {
      renderWithProviders(<AppSettingsScreen />);
      await userEvent.click(await screen.findByRole("button", { name: "Try it" }));
      expect(await screen.findByText("One was sent. Look at your desktop.")).toBeInTheDocument();
      mocks.notificationTry.mockRejectedValue({ code: "desktop", message: "Your desktop did not show the notification.", details: null });
      await userEvent.click(screen.getByRole("button", { name: "Try it" }));
      expect(await screen.findByText("Your desktop did not show the notification.")).toBeInTheDocument();
    });

    it("say it when this desktop shows none", async () => {
      mocks.notificationSettings.mockResolvedValue({ on: true, possible: false });
      renderWithProviders(<AppSettingsScreen />);
      expect(await screen.findByText(/^This desktop does not show notifications\./)).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Try it" })).toBeDisabled();
    });

    it("are read again after an error", async () => {
      mocks.notificationSettings.mockRejectedValueOnce({ code: "storage", message: "database is locked", details: null });
      renderWithProviders(<AppSettingsScreen />);
      expect(await screen.findByText("database is locked")).toBeInTheDocument();
      await userEvent.click(screen.getByRole("button", { name: "Try again" }));
      expect(await row()).toHaveAttribute("aria-pressed", "true");
    });
  });
});
