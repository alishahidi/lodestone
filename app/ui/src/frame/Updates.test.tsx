import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import type { Updates } from "@/bindings";
import { AppSettingsScreen } from "@/screens/AppSettingsScreen";
import { healthy } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { Early, SEEN_KEY } from "./Early";
import { MayLookForUpdates, UpdateLine } from "./Updates";

const mocks = vi.hoisted(() => ({
  aboutApp: vi.fn(),
  healthCheck: vi.fn(),
  linkOpen: vi.fn(),
  settingsGetApp: vi.fn(),
  notificationSettings: vi.fn(),
  updatesLook: vi.fn(),
  updatesSetOn: vi.fn(),
  updatesSkip: vi.fn(),
}));
vi.mock("@/bindings", () => ({ commands: mocks }));

const command = "curl -fsSL https://example.org/install.sh | sh";
const release = { version: "0.1.0-alpha.4", notes: "- Faster **boards**", page: "https://example.org/v0.1.0-alpha.4" };
let known: Updates;

beforeEach(() => {
  vi.resetAllMocks();
  localStorage.setItem(SEEN_KEY, "1");
  known = { on: true, release, skipped: false, command, asked_at: Date.now(), problem: null };
  mocks.aboutApp.mockResolvedValue({ version: "0.1.0-alpha.3", stage: "alpha", system: "Ubuntu", data_dir: "/data" });
  mocks.healthCheck.mockResolvedValue(healthy);
  mocks.linkOpen.mockResolvedValue(null);
  mocks.settingsGetApp.mockResolvedValue({ theme: "dark", data_dir: "/data", claude_path: null, go_on_after_limit: false, open_with: { editor: "", terminal: "", files: "" } });
  mocks.notificationSettings.mockResolvedValue({ on: true, possible: true });
  mocks.updatesLook.mockImplementation(async () => ({ ...known }));
  mocks.updatesSetOn.mockImplementation(async (on: boolean) => ((known.on = on), null));
  mocks.updatesSkip.mockImplementation(async () => ((known.skipped = true), null));
});

const click = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));

it("a newer version is a line that opens what is new, the page and the command", async () => {
  renderWithProviders(<UpdateLine />);
  await screen.findByRole("button", { name: "Update available" });
  expect(screen.queryByRole("dialog")).toBeNull();
  await click("Update available");
  const dialog = await screen.findByRole("dialog", { name: "Lodestone 0.1.0-alpha.4 is available" });
  expect(await within(dialog).findByText("You have 0.1.0-alpha.3.")).toBeInTheDocument();
  expect(within(dialog).getByText("boards")).toBeInTheDocument();
  expect(within(dialog).getByText(command)).toBeInTheDocument();
  expect(dialog).toHaveTextContent("close Lodestone and open it again");
  await click("Open release page");
  expect(mocks.linkOpen).toHaveBeenCalledWith(release.page);
});

it("built from source, there is no command", async () => {
  known.command = null;
  renderWithProviders(<UpdateLine />);
  await click("Update available");
  const dialog = await screen.findByRole("dialog");
  expect(dialog).toHaveTextContent("built from source");
  expect(within(dialog).queryByRole("button", { name: "Copy update command" })).toBeNull();
});

it("a skipped version is not named any more", async () => {
  renderWithProviders(<UpdateLine />);
  await click("Update available");
  await click("Skip this version");
  expect(mocks.updatesSkip).toHaveBeenCalledWith("0.1.0-alpha.4");
  await waitFor(() => expect(screen.queryByRole("button", { name: "Update available" })).toBeNull());
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("asks once whether it may look, after the notice about the alpha", async () => {
  localStorage.clear();
  known = { ...known, on: null, release: null, asked_at: null };
  renderWithProviders(
    <Early>
      <MayLookForUpdates />
    </Early>,
  );
  await screen.findByRole("dialog", { name: "About this alpha" });
  expect(screen.getAllByRole("dialog")).toHaveLength(1);
  await click("Got it");
  expect(await screen.findByRole("dialog", { name: "Should Lodestone look for updates?" })).toHaveTextContent("GitHub sees your IP address");
  expect(mocks.updatesSetOn).not.toHaveBeenCalled();
  await click("Yes, once a day");
  expect(mocks.updatesSetOn).toHaveBeenCalledExactlyOnceWith(true);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});

it("closing the question is a no", async () => {
  known = { ...known, on: null, release: null };
  renderWithProviders(<MayLookForUpdates />);
  await screen.findByRole("dialog");
  await userEvent.keyboard("{Escape}");
  expect(mocks.updatesSetOn).toHaveBeenCalledExactlyOnceWith(false);
});

it("the settings switch it, ask now, and say when GitHub could not be asked", async () => {
  known.release = null;
  renderWithProviders(<AppSettingsScreen />);
  expect(await screen.findByText("You have the newest version. Last checked: just now.")).toBeInTheDocument();
  await click("Look for updates once a day");
  expect(mocks.updatesSetOn).toHaveBeenCalledWith(false);
  await waitFor(() => expect(screen.getByRole("button", { name: "Look for updates once a day" })).toHaveAttribute("aria-pressed", "false"));
  known.problem = "curl: (6) Could not resolve host: api.github.com";
  await click("Check now");
  expect(mocks.updatesLook).toHaveBeenLastCalledWith(true);
  expect(await screen.findByText(/^GitHub could not be asked \(just now\)\. curl: \(6\)/)).toBeInTheDocument();
});

it("the settings show also a version that was skipped", async () => {
  known.skipped = true;
  renderWithProviders(<AppSettingsScreen />);
  await click("What is new");
  const dialog = await screen.findByRole("dialog", { name: "Lodestone 0.1.0-alpha.4 is available" });
  expect(within(dialog).queryByRole("button", { name: "Skip this version" })).toBeNull();
});
