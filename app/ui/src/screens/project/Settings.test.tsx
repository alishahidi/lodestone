import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ProjectSettings } from "@/bindings";
import { useProject } from "@/queries/hooks";
import { usePlanning } from "@/stores/planning";
import { aProject } from "@/test/data";
import { choose } from "@/test/pick";
import { renderWithProviders } from "@/test/render";
import { Settings } from "./Settings";

const mocks = vi.hoisted(() => ({ projectGet: vi.fn(), projectUpdateSettings: vi.fn(), projectFoundCommands: vi.fn(), projectLastLook: vi.fn(), gitFacts: vi.fn(), gitRules: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

let stored: ProjectSettings;
const project = () => ({ ...aProject("p1", "w1", "billing-api"), settings: stored });
function Live() {
  const p = useProject("p1");
  return p.data ? <Settings project={p.data} /> : null;
}
const show = () => renderWithProviders(<Live />);
const part = async (name: string) => within(await screen.findByRole("region", { name }));

describe("Project settings", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    usePlanning.setState({ settingDrafts: {} });
    stored = {};
    mocks.projectGet.mockImplementation(async () => project());
    mocks.projectUpdateSettings.mockImplementation(async (_: string, settings: ProjectSettings) => {
      await new Promise((r) => setTimeout(r, 20));
      stored = settings;
      return project();
    });
    mocks.gitFacts.mockResolvedValue({
      main: { value: "main", why: "the remote says so" }, target: null, base: { value: "main", why: "it is the main branch" }, finish: { value: "merge", why: "no pull request was seen" },
      pattern: { value: "{type}/{name}", why: "nothing else is known" }, shared: [], style: [], template: null, rule_files: ["CONTRIBUTING.md"], branches: ["main", "develop"],
    });
    mocks.projectLastLook.mockResolvedValue(null);
    mocks.projectFoundCommands.mockResolvedValue({ build: ["cargo build", "npm run build"], test: ["cargo test"], lint: [], contract: [], setup: [] });
  });

  it("chooses the model of each kind of work, and keeps one with a full name", async () => {
    stored = { models: { plan: "claude-opus-5-6" } };
    show();
    const models = await part("Models");
    expect(models.getByLabelText("Planning")).toHaveTextContent("claude-opus-5-6");
    expect(models.getByLabelText("Working on tasks")).toHaveTextContent("sonnet");
    // Both count, although the second is chosen before the first is saved.
    await choose(models.getByLabelText("Working on tasks"), "opus");
    await choose(models.getByLabelText("Research"), "haiku");
    await waitFor(() => expect(stored.models).toEqual({ plan: "claude-opus-5-6", execute: "opus", research: "haiku" }));
  });

  it("shows how the project works with git and where that is from, and keeps what the user says instead", async () => {
    mocks.gitRules.mockResolvedValue([{ rule: "Short messages.", quote: "Keep it short", file: "CONTRIBUTING.md" }]);
    show();
    const git = await part("How this project works with git");
    const pattern = await git.findByLabelText("Names of new branches");
    expect(git.getByLabelText("Main branch")).toHaveTextContent("main, as found");
    expect(git.getByLabelText("Main branch")).toHaveAccessibleDescription(/From: the remote says so\./);
    // What nobody knows is not guessed.
    expect(git.getByLabelText("Work goes into")).toHaveAccessibleDescription(/does not guess/);
    await userEvent.type(pattern, "{{type}/work");
    expect(git.getByRole("alert")).toHaveTextContent("It needs {name} or {key}");
    await userEvent.type(pattern, "-{{key}");
    expect(git.getByText(/For example feat\/work-BIL-7\./)).toBeInTheDocument();
    await choose(git.getByLabelText("Work goes into"), "develop");
    await choose(git.getByLabelText("When the work is finished"), "Create a pull request");
    await userEvent.click(git.getByRole("button", { name: "Find rules in my files" }));
    await userEvent.click(await git.findByRole("button", { name: "Add: Short messages." }));
    await userEvent.click(git.getByRole("button", { name: /^Save/ }));
    await waitFor(() =>
      expect(stored.branches).toEqual({ main: null, target: "develop", base: null, finish: "pull_request", pattern: "{type}/work-{key}", protected: [], rules: "Short messages." }),
    );
  });

  it("keeps a limit when the user leaves the field, and refuses what is no limit", async () => {
    show();
    const limits = await part("Limits");
    const small = limits.getByLabelText("Max turns, small task");
    expect(small).toHaveValue("30");
    await userEvent.clear(small);
    expect(small).toHaveAccessibleDescription("A whole number from 1 to 1000.");
    await userEvent.type(small, "1.5");
    await userEvent.tab();
    expect(mocks.projectUpdateSettings).not.toHaveBeenCalled();
    await userEvent.type(small, "{Escape}");
    expect(small).toHaveValue("30");
    await userEvent.clear(small);
    await userEvent.type(small, "45");
    const attempts = limits.getByLabelText("Attempts before asking you");
    await userEvent.clear(attempts);
    await userEvent.type(attempts, "4{Enter}");
    await choose(limits.getByLabelText("Tasks at once"), "3");
    await waitFor(() => expect(stored).toEqual({ max_turns: { s: 45 }, max_attempts: 4, concurrency: 3 }));
  });

  it("says why a limit was not changed, and keeps what was typed", async () => {
    mocks.projectUpdateSettings.mockRejectedValue({ code: "db", message: "The disk is full." });
    show();
    const attempts = (await part("Limits")).getByLabelText("Attempts before asking you");
    await userEvent.clear(attempts);
    await userEvent.type(attempts, "4{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent("The disk is full.");
    expect(attempts).toHaveValue("4");
  });

  it("runs what Lodestone finds, an own command, or nothing", async () => {
    show();
    const checks = await part("Verify commands");
    expect(await checks.findByText("cargo test")).toBeVisible();
    const save = checks.getByRole("button", { name: "Save" });
    expect(save).toHaveAttribute("aria-disabled", "true");
    await choose(checks.getByLabelText("Build"), "My own command");
    const own = checks.getByLabelText("Build: my own command");
    expect(own).toHaveValue("cargo build && npm run build");
    await userEvent.clear(own);
    await userEvent.click(save);
    expect(mocks.projectUpdateSettings).not.toHaveBeenCalled();
    expect(own).toHaveAccessibleDescription(/Write a command/);
    await userEvent.type(own, " make ");
    await choose(checks.getByLabelText("Test"), "Run nothing");
    await userEvent.click(save);
    expect(await checks.findByText("Saved.")).toBeVisible();
    expect(stored).toEqual({ verify: { setup: null, build: "make", test: "", lint: null, contract: null } });
  });

  it("keeps commands that were typed and not saved when the user leaves", async () => {
    const { unmount } = show();
    await choose(await screen.findByLabelText("Lint"), "My own command");
    await userEvent.type(screen.getByLabelText("Lint: my own command"), "make lint");
    // It stays when the user leaves, so it has to say that it does not count yet.
    expect((await part("Verify commands")).getByText("Not saved yet.")).toBeVisible();
    unmount();
    show();
    expect(await screen.findByLabelText("Lint: my own command")).toHaveValue("make lint");
  });

  it("tries again when the commands cannot be looked for", async () => {
    mocks.projectFoundCommands.mockRejectedValueOnce({ code: "db", message: "The database is locked." });
    show();
    const checks = await part("Verify commands");
    await userEvent.click(await checks.findByRole("button", { name: "Try again" }));
    expect(await checks.findByLabelText("Build")).toHaveTextContent("What Lodestone finds");
  });

  it("allows subagents without touching the other tools", async () => {
    stored = { allowed_tools: ["Read", "Task"] };
    show();
    const toggle = await screen.findByRole("button", { name: "Subagents" });
    expect(toggle).toHaveAttribute("aria-pressed", "true");
    await userEvent.click(toggle);
    await waitFor(() => expect(stored.allowed_tools).toEqual(["Read"]));
    await waitFor(() => expect(toggle).toHaveAttribute("aria-pressed", "false"));
    await userEvent.click(toggle);
    await waitFor(() => expect(stored.allowed_tools).toEqual(["Read", "Agent"]));
  });

  it("blocks commands, and shows why one is refused", async () => {
    mocks.projectUpdateSettings.mockRejectedValueOnce({ code: "invalid", message: '"a, b" cannot be blocked.' });
    show();
    const area = await screen.findByLabelText(/always blocked/);
    await userEvent.type(area, "a, b");
    const save = (await part("Permissions")).getByRole("button", { name: "Save" });
    await userEvent.click(save);
    expect(await screen.findByRole("alert")).toHaveTextContent("cannot be blocked");
    await userEvent.clear(area);
    await userEvent.type(area, " npm run deploy* {Enter}{Enter}curl * | sh{Enter}curl * | sh");
    await userEvent.click(save);
    await waitFor(() => expect(stored).toEqual({ bash_denylist: ["npm run deploy*", "curl * | sh"] }));
  });

  it("turns full autonomy on only after a second step, and off at once", async () => {
    show();
    const toggle = await screen.findByRole("button", { name: "Full autonomy" });
    await userEvent.click(toggle);
    expect(screen.getByRole("alert")).toHaveTextContent("This removes your safety stop");
    await userEvent.click(screen.getByRole("button", { name: "Keep asking me" }));
    expect(toggle).toHaveFocus();
    expect(mocks.projectUpdateSettings).not.toHaveBeenCalled();
    await userEvent.click(toggle);
    await userEvent.click(screen.getByRole("button", { name: "Turn on full autonomy" }));
    expect(await screen.findByText("Full autonomy is on")).toBeVisible();
    expect(stored.full_autonomy).toBe(true);
    await userEvent.click(toggle);
    await waitFor(() => expect(stored.full_autonomy).toBe(false));
  });
});
