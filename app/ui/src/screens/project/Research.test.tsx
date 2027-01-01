import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ResearchDocument, Task, TaskDetail } from "@/bindings";
import { usePlanning } from "@/stores/planning";
import { aProject, aRun, aTask } from "@/test/data";
import { take } from "@/test/pick";
import { renderWithProviders } from "@/test/render";
import { ResearchSection } from "./research/ResearchView";
import { Settings } from "./Settings";
import { TaskDrawer } from "./task/TaskDrawer";

const mocks = vi.hoisted(() => ({
  researchDocuments: vi.fn(),
  researchSave: vi.fn(),
  researchVersions: vi.fn(),
  projectUpdateSettings: vi.fn(),
  projectFoundCommands: vi.fn(), projectLastLook: vi.fn(),
  projectGet: vi.fn(),
  gitFacts: vi.fn(),
  taskDetail: vi.fn(),
  taskDiff: vi.fn(),
  runLog: vi.fn(),
  taskCheckpoints: vi.fn(),
  workNow: vi.fn(),
}));
vi.mock("@/bindings", () => ({ commands: mocks, events: {} }));

const found = (change: Partial<ResearchDocument> = {}): ResearchDocument => ({
  id: "d1",
  path: ".lodestone/docs/research/BIL-1-rates.md",
  title: "Compare rates",
  short: "Use Acme Rates.",
  task_id: "t1",
  task_key: "BIL-1",
  document: { kind: "research", name: "BIL-1-rates.md", version: 1, content: "# Compare rates\n\nUse Acme Rates.", updated_at: 0 },
  ...change,
});
const task = (change: Partial<Task> = {}) => aTask(1, { tags: ["#Research"], scope_paths: [], status: "done", attempts: 1, acceptance_criteria: ["It names one"], ...change });
const detail = (t: Task, words: string | null): TaskDetail => ({
  task: t, runs: [aRun("r1", { kind: "research" })], needs_elsewhere: [], blocks_elsewhere: [], branch: "lodestone/a", max_attempts: 2, tokens: 0,
  over_estimate: false, asks: [], messages: [], pausing: false, cancelling: false, found: words,
});

describe("Research", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.gitFacts.mockResolvedValue({
      main: null, target: null, base: null, finish: { value: "merge", why: "nothing else is known" }, pattern: { value: "{type}/{name}", why: "nothing else is known" },
      shared: [], style: [], template: null, rule_files: [], branches: [],
    });
    usePlanning.setState({ edits: {} });
    mocks.researchDocuments.mockResolvedValue([found(), found({ id: "d2", title: "Old one", task_id: null, task_key: null })]);
    mocks.runLog.mockResolvedValue({ lines: [], next: 0, cut: false, more: false });
    mocks.projectGet.mockResolvedValue(aProject("p1", "w1", "billing-api"));
    mocks.projectLastLook.mockResolvedValue(null);
    mocks.projectFoundCommands.mockResolvedValue({ build: [], test: [], lint: [], contract: [], setup: [] });
  });

  it("lists what was found out, and saves what the user makes of it", async () => {
    const user = userEvent.setup();
    mocks.researchSave.mockResolvedValue({ ...found().document, version: 2 });
    renderWithProviders(<ResearchSection projectId="p1" />);
    await user.click(await screen.findByRole("button", { name: /BIL-1 Compare rates/ }));
    const drawer = await screen.findByRole("dialog", { name: "Compare rates" });
    await user.click(within(drawer).getByRole("button", { name: "Edit" }));
    await user.type(within(drawer).getByRole("textbox", { name: "BIL-1-rates.md" }), " Always.");
    // Another document of research has its own unsaved text.
    expect(Object.keys(usePlanning.getState().edits)).toEqual(["p1/research/d1"]);
    await user.click(within(drawer).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(mocks.researchSave).toHaveBeenCalledWith("p1", "d1", "# Compare rates\n\nUse Acme Rates. Always.", 1));
  });

  it("shows the versions of its own document", async () => {
    const user = userEvent.setup();
    mocks.researchVersions.mockResolvedValue([{ version: 1, content: "x", created_at: 0 }]);
    renderWithProviders(<ResearchSection projectId="p1" />);
    await user.click(await screen.findByRole("button", { name: /Old one/ }));
    await user.click(await screen.findByRole("button", { name: "History" }));
    expect(await screen.findByText("There is only one version so far.")).toBeVisible();
    expect(mocks.researchVersions).toHaveBeenCalledWith("p1", "d2");
  });

  it("says that there is none, or that it could not be loaded", async () => {
    mocks.researchDocuments.mockResolvedValueOnce([]);
    const { unmount } = renderWithProviders(<ResearchSection projectId="p1" />);
    expect(await screen.findByText(/later tasks read it/)).toBeVisible();
    unmount();
    mocks.researchDocuments.mockRejectedValue({ code: "db", message: "The disk is full." });
    renderWithProviders(<ResearchSection projectId="p1" />);
    expect(await screen.findByText("Could not load the research")).toBeVisible();
  });

  it("is the result of its task, in the place of a diff", async () => {
    mocks.taskDetail.mockResolvedValue(detail(task(), null));
    renderWithProviders(<TaskDrawer task={task()} all={[task()]} onClose={vi.fn()} />);
    await userEvent.click(await screen.findByRole("tab", { name: "Result" }));
    expect(await screen.findByText(".lodestone/docs/research/BIL-1-rates.md")).toBeVisible();
    expect(screen.getByText("changes no files")).toBeVisible();
    expect(screen.queryByRole("tab", { name: "Changes" })).toBeNull();
    expect(screen.queryByText("Commit")).toBeNull();
    expect(mocks.taskDiff).not.toHaveBeenCalled();
  });

  it("shows a result that was not accepted, and what accepting it means", async () => {
    const waits = task({ status: "needs_human", status_reason: "Acceptance review: 0 of 1 criteria met." });
    mocks.taskDetail.mockResolvedValue(detail(waits, "Two services are named."));
    renderWithProviders(<TaskDrawer task={waits} all={[waits]} onClose={vi.fn()} />);
    await userEvent.click(await screen.findByRole("tab", { name: "Result" }));
    expect(await screen.findByText("Two services are named.")).toBeVisible();
    expect(screen.getByText(/not accepted yet/)).toBeVisible();
    await take("More for BIL-1", /^Mark as done/);
    expect(await screen.findByText(/becomes a document that later tasks read/)).toBeVisible();
    expect(mocks.taskDiff).not.toHaveBeenCalled();
  });

  it("reviews the design until the user turns that off", async () => {
    const project = { ...aProject("p1", "w1", "billing-api"), settings: {} };
    mocks.projectUpdateSettings.mockResolvedValue(project);
    renderWithProviders(<Settings project={project} />);
    await userEvent.click(screen.getByRole("button", { name: "Design review" }));
    expect(mocks.projectUpdateSettings).toHaveBeenCalledWith("p1", { design_review: false });
  });

  it("asks how the project is started only when the user wants pictures", async () => {
    const project = { ...aProject("p1", "w1", "billing-api"), settings: {} };
    const { unmount } = renderWithProviders(<Settings project={project} />);
    expect(screen.getByRole("button", { name: "Pictures for the design review" })).toHaveAttribute("aria-pressed", "false");
    expect(screen.queryByLabelText("Dev server command")).toBeNull();
    unmount();

    const settings = { design_screenshots: true };
    mocks.projectUpdateSettings.mockResolvedValue(project);
    mocks.projectGet.mockResolvedValue({ ...project, settings });
    renderWithProviders(<Settings project={{ ...project, settings }} />);
    const save = within(screen.getByRole("region", { name: "Look and feel" })).getByRole("button", { name: "Save" });
    // It keeps the focus, so it is not `disabled`.
    expect(save).toHaveAttribute("aria-disabled", "true");
    await userEvent.type(screen.getByLabelText("Dev server command"), " npm run dev ");
    const pages = screen.getByLabelText("Pages, one on each line");
    await userEvent.type(pages, "https://acme.example");
    expect(screen.getByRole("alert")).toHaveTextContent("is no page of the project");
    await userEvent.click(save);
    expect(save).toHaveAttribute("aria-disabled", "true");
    expect(mocks.projectUpdateSettings).not.toHaveBeenCalled();
    await userEvent.clear(pages);
    await userEvent.type(pages, "/invoices{Enter}{Enter}/customers");
    await userEvent.click(save);
    expect(mocks.projectUpdateSettings).toHaveBeenCalledWith("p1", {
      design_screenshots: true,
      dev_server: "npm run dev",
      design_pages: ["/invoices", "/customers"],
    });
  });

  it("looks on the web until the user turns that off", async () => {
    const project = { ...aProject("p1", "w1", "billing-api"), settings: { max_attempts: 3 } };
    mocks.projectUpdateSettings.mockRejectedValue({ code: "db", message: "The disk is full." });
    mocks.projectGet.mockResolvedValue(project);
    renderWithProviders(<Settings project={project} />);
    const web = screen.getByRole("button", { name: "Look on the web" });
    expect(web).toHaveAttribute("aria-pressed", "true");
    await userEvent.click(web);
    expect(mocks.projectUpdateSettings).toHaveBeenCalledWith("p1", { max_attempts: 3, research_web: false });
    expect(await screen.findByRole("alert")).toHaveTextContent("The disk is full.");
  });
});
