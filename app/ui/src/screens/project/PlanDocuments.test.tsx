import { act, renderHook, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Link } from "react-router";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ApprovedMilestone, PlanDocument, PlanDraft, Roadmap, Task, WrittenDocuments } from "@/bindings";
import { emptyTask } from "@/lib/roadmap";
import { usePlanning } from "@/stores/planning";
import { useTaskEdits } from "@/stores/taskEdits";
import { aProject, aProjectBudget, aSummary, healthy, missing } from "@/test/data";
import { choose, take } from "@/test/pick";
import { renderWithProviders } from "@/test/render";
import { ProjectScreen } from "./ProjectScreen";

const mocks = vi.hoisted(() => ({
  workNow: vi.fn(),
  attachList: vi.fn(),
  planSaveRoadmap: vi.fn(),
  projectFilesLike: vi.fn(),
  healthCheck: vi.fn(),
  projectGet: vi.fn(),
  projectList: vi.fn(),
  activityList: vi.fn(),
  planGet: vi.fn(),
  planCancel: vi.fn(),
  planWriteDocuments: vi.fn(),
  planWriteRoadmap: vi.fn(),
  planDocuments: vi.fn(),
  planSaveDocument: vi.fn(),
  planDocumentVersions: vi.fn(),
  planApprove: vi.fn(),
  projectStart: vi.fn(),
  projectTrustInfo: vi.fn(),
  planApproved: vi.fn(),
  planSizeRequest: vi.fn(),
  planAnswer: vi.fn(),
  projectUpdate: vi.fn(),
  projectFoundCommands: vi.fn(),
  budgetCheck: vi.fn(),
}));
const toast = vi.hoisted(() => ({ warning: vi.fn(), success: vi.fn(), error: vi.fn() }));
vi.mock("sonner", () => ({ toast }));
vi.mock("@/bindings", () => ({ commands: mocks, tauriEvents: { dragEnter: { listen: () => Promise.resolve(() => undefined) }, dragLeave: { listen: () => Promise.resolve(() => undefined) }, dragDrop: { listen: () => Promise.resolve(() => undefined) } }, events: { planProgress: { listen: () => Promise.resolve(() => {}) } } }));

const sized: PlanDraft = {
  project_id: "p1",
  request: "Bill in many currencies",
  answer: { size: "large", reasons: ["New module"], tags: [], token_estimates: { small: 1, medium: 2, large: 3 } },
  size: "large",
  questions: [
    { asked: { question: "When is the rate fixed?", options: ["On issue", "On payment"], default_option: "On issue" } },
  ],
  created_at: 0,
  updated_at: 0,
};
const documented = { ...sized, documents_at: 10 };
const planned = { ...documented, roadmap_at: 30 };

const prd = (change: Partial<PlanDocument> = {}): PlanDocument => ({
  kind: "prd",
  name: "PRD.md",
  version: 1,
  content: "# Many currencies\n\n- **Daily** rates",
  updated_at: 20,
  ...change,
});
const files = (document: PlanDocument, change: Partial<WrittenDocuments> = {}): WrittenDocuments => ({
  documents: [{ ...prd(), kind: "rules", name: "RULES.md", content: "# Rules" }, document],
  roadmap: {
    token_estimate: 500_000,
    milestones: [
      {
        title: "Rates",
        goal: "Rates are known.",
        token_estimate: 500_000,
        tasks: [1, 2].map((n) => ({
          id: `T${n}`,
          title: `Task number ${n}`,
          description: "",
          tags: [],
          size: "m" as const,
          scope_paths: [],
          context_files: [],
          acceptance_criteria: ["`make test` passes"],
          depends_on: n > 1 ? ["T1"] : [],
          token_estimate: 250_000,
        })),
      },
    ],
  },
  roadmap_version: 4,
  roadmap_problems: [],
  ...change,
});

const approved = { ...planned, approved_at: 50 };
const aTask = (key: string, title: string, status: Task["status"]): Task => ({
  id: key,
  key,
  project_id: "p1",
  milestone_id: "m1",
  title,
  description: "",
  tags: [],
  size: "m",
  scope_paths: [],
  context_files: [],
  acceptance_criteria: [],
  depends_on: [],
  token_estimate: 250_000,
  status,
  attempts: 0,
  order: 0,
  created_at: 50,
  updated_at: 50,
});
const milestones: ApprovedMilestone[] = [
  {
    milestone: {
      id: "m1",
      project_id: "p1",
      title: "Rates",
      goal: "Rates are known.",
      order: 0,
      branch: "lodestone/rates-7k2q",
      status: "todo",
      created_at: 50,
      updated_at: 50,
    },
    tasks: [aTask("BIL-49", "Read `rates.csv`", "ready"), aTask("BIL-50", "Keep rates", "todo")],
  },
];

const show = () => renderWithProviders(<><Link to="/p/p1/plan">Back to the plan</Link><ProjectScreen /></>, { route: "/p/p1/plan", path: "/p/:id/:tab?" });
const box = () => screen.findByRole("textbox", { name: "PRD.md" });

describe("The written plan", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.attachList.mockResolvedValue([]);
    mocks.projectFilesLike.mockResolvedValue([]);
    mocks.workNow.mockResolvedValue({ running: [], paused: [], with_you: [], plans: [], needs_you: [], commits: [], ended: [], asks: [] });
    usePlanning.setState({ texts: {}, runs: {}, views: {}, edits: {} });
    const project = aProject("p1", "w1", "billing-api", "draft");
    mocks.healthCheck.mockResolvedValue(healthy);
    mocks.projectGet.mockResolvedValue(project);
    mocks.projectList.mockResolvedValue([aSummary(project)]);
    mocks.activityList.mockResolvedValue([]);
    mocks.planGet.mockResolvedValue(planned);
    mocks.planDocuments.mockResolvedValue(files(prd()));
    const { limits, rules } = aProjectBudget(50, "open");
    mocks.budgetCheck.mockResolvedValue({ planned: 0, limits, rules, warnings: [] });
  });

  it("says before the approval that the plan is too much, and still lets the user approve it", async () => {
    const { limits, rules } = aProjectBudget(50, "open");
    const warnings = [
      { scope: "project", percent: 117, tasks: 2 },
      { scope: "task", percent: 95, tasks: 1 },
    ];
    // The limit for one task is not shown as something that is left.
    const withTask = limits.map((l) => (l.scope === "task" ? { ...l, limit: { ...l, limit: 260_000, percent: 0, level: "open" } } : l));
    mocks.budgetCheck.mockResolvedValue({ planned: 0, limits: withTask, rules, warnings });
    show();
    const list = await screen.findByRole("list", { name: "Budget warnings" });
    expect(mocks.budgetCheck).toHaveBeenCalledWith("p1", [250_000, 250_000]);
    expect(list).toHaveTextContent("Over the project budget");
    expect(list).toHaveTextContent("This plan would take billing-api to 117% of its 100k this month. Runs pause at 90%.");
    expect(list).toHaveTextContent("1 task would come too close to the limit of 260k for one task");
    expect(screen.getByText("Left in this project").parentElement).toHaveTextContent("40k");
    expect(screen.getByRole("button", { name: "Approve and start" })).toBeInTheDocument();
    expect(screen.queryByText("Planned already")).toBeNull();
    await userEvent.click(within(list).getAllByRole("button", { name: "Raise the limit" })[0]!);
    expect(screen.getByRole("dialog", { name: "Limit: This project" })).toBeInTheDocument();
  });

  it("counts what is planned already, and says so", async () => {
    const { limits, rules } = aProjectBudget(50, "open");
    const warnings = [{ scope: "project", percent: 130, tasks: 2 }];
    mocks.budgetCheck.mockResolvedValue({ planned: 30_000, limits, rules, warnings });
    show();
    const list = await screen.findByRole("list", { name: "Budget warnings" });
    expect(list).toHaveTextContent("What is planned already and this plan would take billing-api to 130%");
    expect(screen.getByText("Planned already").parentElement).toHaveTextContent("about 30k");
  });

  it("writes the documents, shows them, and goes on with the roadmap", async () => {
    mocks.planGet.mockResolvedValue(sized);
    mocks.planWriteDocuments.mockResolvedValueOnce({ draft: documented, kept: ["RULES.md"] });
    let finish!: (written: object) => void;
    mocks.planWriteRoadmap.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Write the plan with sensible defaults" }));
    expect(await screen.findByRole("heading", { name: "Many currencies" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "The plan" })).toHaveFocus();
    expect(toast.warning.mock.calls[0]?.[0]).toContain("You changed RULES.md during the run");
    expect(screen.getByRole("status")).toHaveTextContent("Writing the roadmap");
    expect(screen.getByRole("button", { name: "Cancel" })).toBeEnabled();
    const tabs = screen.getByRole("tablist", { name: "The plan" });
    await userEvent.click(within(tabs).getByRole("tab", { name: "Roadmap" }));
    expect(screen.getByText("The roadmap is being written from the documents.")).toBeInTheDocument();

    await act(async () => finish(planned));
    expect(await screen.findByText("Rates are known.")).toBeInTheDocument();
    expect(screen.getByText("Task number 2")).toBeInTheDocument();
    expect(screen.getAllByText("make test")).toHaveLength(2);
    const side = screen.getByRole("region", { name: "Before you approve" });
    expect(side).toHaveTextContent("Tasks2");
    expect(side).toHaveTextContent("Estimateabout 0.5M");
    expect(mocks.planWriteDocuments).toHaveBeenCalledTimes(1);
  });

  it("saves an edit, and keeps it while another tab is open", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Edit" }));
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
    await userEvent.type(await box(), "\n- Old invoices");
    await userEvent.click(screen.getByRole("tab", { name: "RULES.md" }));
    await userEvent.click(screen.getByRole("tab", { name: "PRD.md" }));
    expect(screen.getByText(/not saved yet/)).toBeInTheDocument();
    expect(screen.getByText("Old invoices")).toBeInTheDocument();

    const text = "# Many currencies\n\n- **Daily** rates\n- Old invoices";
    const saved = prd({ version: 2, content: text, updated_at: 40 });
    mocks.planSaveDocument.mockResolvedValueOnce(saved);
    mocks.planDocuments.mockResolvedValue(files(saved));
    await userEvent.click(screen.getByRole("button", { name: "Edit" }));
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(mocks.planSaveDocument).toHaveBeenCalledWith("p1", "prd", text, 1);
    expect(await screen.findByText("Version 2")).toBeInTheDocument();
    // The roadmap does not know the edit.
    expect(await screen.findByText(/changed after the roadmap/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Write the roadmap again" })).toBeEnabled();
  });

  it("does not overwrite a change made elsewhere without asking", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Edit" }));
    await userEvent.type(await box(), "!");
    mocks.planSaveDocument.mockRejectedValueOnce({ code: "changed", message: "Changed.", details: null });
    mocks.planDocuments.mockResolvedValue(files(prd({ version: 2, content: "Theirs" })));
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("PRD.md was changed after you began to edit it");
    expect((await box()) as HTMLTextAreaElement).toHaveValue(`${prd().content}!`);
    mocks.planSaveDocument.mockResolvedValueOnce(prd({ version: 3 }));
    await userEvent.click(screen.getByRole("button", { name: "Save mine" }));
    expect(mocks.planSaveDocument).toHaveBeenLastCalledWith("p1", "prd", `${prd().content}!`, 2);
  });

  it("compares versions and restores one", async () => {
    mocks.planDocuments.mockResolvedValue(files(prd({ version: 3, content: "three" })));
    mocks.planDocumentVersions.mockResolvedValue(
      ["three", "two", "one"].map((content, i) => ({ version: 3 - i, content, created_at: 0 })),
    );
    mocks.planSaveDocument.mockResolvedValueOnce(prd({ version: 4, content: "one" }));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "History" }));
    expect(await screen.findByRole("region", { name: "Changes since version 2" })).toHaveTextContent("-two+three");
    await choose(screen.getByRole("combobox", { name: "Older version" }), /^Version 1,/);
    await userEvent.click(screen.getByRole("button", { name: "Restore version 1" }));
    expect(mocks.planSaveDocument).toHaveBeenCalledWith("p1", "prd", "one", 3);
    await waitFor(() => expect(toast.success).toHaveBeenCalled());
  });

  it("brings back a deleted file", async () => {
    mocks.planDocuments.mockResolvedValue(files(prd({ content: null })));
    mocks.planDocumentVersions.mockResolvedValue([{ version: 1, content: "one", created_at: 0 }]);
    mocks.planSaveDocument.mockResolvedValueOnce(prd());
    show();
    expect(await screen.findByText(/PRD.md was deleted from the project/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "History" }));
    await userEvent.click(await screen.findByRole("button", { name: "Restore version 1" }));
    expect(mocks.planSaveDocument).toHaveBeenCalledWith("p1", "prd", "one", 1);
  });

  it("explains a roadmap that is missing or broken, and needs Claude Code to write one", async () => {
    mocks.healthCheck.mockResolvedValue(missing);
    mocks.planDocuments.mockResolvedValue(files(prd(), { roadmap: null, roadmap_problems: ["Task T1 has no scope."] }));
    show();
    const tabs = await screen.findByRole("tablist", { name: "The plan" });
    await userEvent.click(within(tabs).getByRole("tab", { name: "Roadmap" }));
    expect(screen.getByRole("alert")).toHaveTextContent("Task T1 has no scope.");
    await waitFor(() => expect(screen.getByRole("button", { name: "Write the roadmap again" })).toBeDisabled());
  });

  it("never puts a new task in the place of another one that was added meanwhile", async () => {
    const { result } = renderHook(() => useTaskEdits());
    act(() => result.current.write("p1-new-0", { from: { ...emptyTask, id: "T2" }, task: { ...emptyTask, id: "T2", title: "Mine" } }));
    mocks.planSaveRoadmap.mockResolvedValue(planned);
    show();
    const plan = await screen.findByRole("tablist", { name: "The plan" });
    await userEvent.click(within(plan).getByRole("tab", { name: "Roadmap" }));
    await userEvent.click(await screen.findByText(/2 tasks, about/));
    await userEvent.click(await screen.findByRole("button", { name: "Add a task to Rates" }));
    expect(screen.getByRole("textbox", { name: "Title" })).toHaveValue("Mine");
    await userEvent.click(screen.getByRole("button", { name: "Save the task" }));
    const saved = mocks.planSaveRoadmap.mock.calls[0]?.[1] as Roadmap;
    expect(saved.milestones[0]?.tasks.map((t) => t.id)).toEqual(["T1", "T2", "T3"]);
  });

  it("goes back to the questions and on to the plan without a run", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Back to questions" }));
    await userEvent.click(screen.getByRole("button", { name: "Continue to the plan" }));
    expect(await screen.findByRole("heading", { name: "Many currencies" })).toBeInTheDocument();
    expect(mocks.planWriteDocuments).not.toHaveBeenCalled();
  });

  it("explains why the documents could not be written", async () => {
    mocks.planGet.mockResolvedValue(sized);
    mocks.planWriteDocuments.mockRejectedValueOnce({ code: "run_failed", message: "Not signed in", details: null });
    show();
    await userEvent.click(await screen.findByRole("button", { name: /Write the plan/ }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not write the documents");
    expect(mocks.planWriteRoadmap).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: /Write the plan/ })).toBeEnabled();
  });

  it("approves the plan that is shown, and then shows its tasks", async () => {
    mocks.planApprove.mockResolvedValueOnce(approved);
    mocks.planApproved.mockResolvedValue(milestones);
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Approve only" }));
    expect(mocks.planApprove).toHaveBeenCalledWith("p1", 4, null);
    expect(await screen.findByRole("heading", { name: "Your tasks are saved" })).toHaveFocus();
    const first = await screen.findByRole("region", { name: "Milestone 1: Rates" });
    const tasks = within(first).getAllByRole("listitem");
    expect(tasks.map((t) => t.textContent)).toEqual(["BIL-49Read rates.csvready", "BIL-50Keep ratestodo"]);

    // The documents can still be read, but there is nothing left to approve.
    await userEvent.click(screen.getByRole("button", { name: "Read the documents" }));
    expect(await screen.findByRole("heading", { name: "Many currencies" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Approve|roadmap/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Back to the tasks" }));
    expect(await screen.findByText("BIL-49")).toBeInTheDocument();
  });

  it("approves the plan and starts it at once, when the project is trusted", async () => {
    const project = { ...aProject("p1", "w1", "billing-api"), trusted_at: 1 };
    mocks.projectGet.mockResolvedValue(project);
    mocks.planApprove.mockResolvedValueOnce(approved);
    mocks.planApproved.mockResolvedValue(milestones);
    mocks.projectStart.mockImplementation(() => {
      mocks.projectGet.mockResolvedValue({ ...project, status: "running" });
      return mocks.projectGet();
    });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Approve and start" }));
    expect(mocks.planApprove).toHaveBeenCalledWith("p1", 4, null);
    await waitFor(() => expect(mocks.projectStart).toHaveBeenCalledWith("p1"));
    expect(await screen.findByRole("heading", { name: "Work has started" })).toBeInTheDocument();
  });

  it("asks for trust before it approves and starts", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Approve and start" }));
    expect(await screen.findByRole("dialog", { name: "Do you trust billing-api?" })).toBeInTheDocument();
    expect(mocks.planApprove).not.toHaveBeenCalled();
  });

  it("does not approve what the user has not seen or saved", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Edit" }));
    await userEvent.type(await box(), "!");
    expect(screen.getByRole("button", { name: "Approve only" })).toBeDisabled();
    expect(screen.getByText("PRD.md has changes that are not saved.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Discard" }));

    mocks.planApprove.mockRejectedValueOnce({ code: "changed", message: "The roadmap has changed.", details: null });
    mocks.planDocuments.mockResolvedValue(files(prd(), { roadmap_version: 5 }));
    await userEvent.click(screen.getByRole("button", { name: "Approve only" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("The roadmap has changed.");
    mocks.planApprove.mockResolvedValueOnce(approved);
    mocks.planApproved.mockResolvedValue(milestones);
    // The new one has to be looked at first.
    expect(await screen.findByText(/^The roadmap has changed\. Look/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Approve only" })).toBeDisabled();
    await userEvent.click(within(screen.getByRole("tablist", { name: "The plan" })).getByRole("tab", { name: "Roadmap" }));
    await userEvent.click(screen.getByRole("button", { name: "Approve only" }));
    expect(mocks.planApprove).toHaveBeenLastCalledWith("p1", 5, null);
  });

  it("drafts the tasks of a medium request without questions or documents", async () => {
    const medium: PlanDraft = { ...sized, size: "medium", questions: null };
    mocks.planGet.mockResolvedValue(medium);
    mocks.planWriteRoadmap.mockResolvedValueOnce({ ...medium, roadmap_at: 30 });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Draft the tasks" }));
    expect(await screen.findByRole("heading", { name: "The tasks" })).toHaveFocus();
    expect(await screen.findByText("Task number 2")).toBeVisible();
    expect(screen.queryByRole("tab", { name: "PRD.md" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Approve only" })).toBeEnabled();
    // Back, and forward again without another run.
    await userEvent.click(screen.getByRole("button", { name: "Back to the request" }));
    await userEvent.click(screen.getByRole("button", { name: "Continue to the tasks" }));
    expect(await screen.findByText("Task number 2")).toBeInTheDocument();
    expect(mocks.planWriteRoadmap).toHaveBeenCalledTimes(1);
  });

  it("plans the next request after an approved plan", async () => {
    mocks.planGet.mockResolvedValue(approved);
    mocks.planApproved.mockResolvedValue(milestones);
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Plan another request" }));
    const request = await screen.findByRole("textbox", { name: /What do you want to build/ });
    expect(request).toHaveValue("");
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Back to the approved plan" }));
    await userEvent.click(await screen.findByRole("button", { name: "Plan another request" }));

    mocks.planSizeRequest.mockResolvedValueOnce({ ...sized, request: "Dark theme", questions: null });
    await userEvent.type(await screen.findByRole("textbox", { name: /What do you want/ }), "Dark theme");
    await take("Other ways", /^Size this request/);
    expect(await screen.findByRole("button", { name: "Continue to questions" })).toBeEnabled();
  });

  const focusWindow = () =>
    act(async () => {
      window.dispatchEvent(new Event("visibilitychange"));
      await new Promise((r) => setTimeout(r, 50));
    });

  it("does not approve a roadmap that changed behind another tab", async () => {
    show();
    const tab = (name: string) => within(screen.getByRole("tablist", { name: "The plan" })).getByRole("tab", { name });
    await screen.findByRole("button", { name: "Approve only" });
    mocks.planDocuments.mockResolvedValue(files(prd(), { roadmap_version: 5 }));
    await focusWindow();
    expect(screen.getByRole("button", { name: "Approve only" })).toBeDisabled();
    await userEvent.click(tab("Roadmap"));
    await userEvent.click(tab("PRD.md"));
    expect(screen.getByRole("button", { name: "Approve only" })).toBeEnabled();
  });

  it("shows what each task does and which files it may change", async () => {
    const plan = files(prd());
    Object.assign(plan.roadmap!.milestones[0]!.tasks[0]!, {
      description: "Drops the old table first.",
      scope_paths: ["src/db/**", "tests/db/**"],
    });
    mocks.planDocuments.mockResolvedValue(plan);
    show();
    await userEvent.click(within(await screen.findByRole("tablist", { name: "The plan" })).getByRole("tab", { name: "Roadmap" }));
    expect(screen.getByText("Drops the old table first.")).toBeInTheDocument();
    expect(screen.getByText("May change: src/db/**, tests/db/**")).toBeInTheDocument();
  });

  it("does not let an unsaved document stop a plan that has none", async () => {
    usePlanning.setState({ edits: { "p1/prd": { text: "mine", version: 1 } } });
    mocks.planGet.mockResolvedValue({ ...planned, size: "medium" });
    show();
    expect(await screen.findByRole("button", { name: "Approve only" })).toBeEnabled();
  });

  it("forgets a saved edit also when the editor was closed meanwhile", async () => {
    let done!: (document: PlanDocument) => void;
    mocks.planSaveDocument.mockReturnValueOnce(new Promise((resolve) => (done = resolve)));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Edit" }));
    await userEvent.type(await box(), "!");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    await userEvent.click(screen.getByRole("button", { name: "Preview" }));
    const saved = prd({ version: 2, content: `${prd().content}!`, updated_at: 25 });
    mocks.planDocuments.mockResolvedValue(files(saved));
    await act(async () => done(saved));
    await waitFor(() => expect(screen.queryByText(/not saved yet/)).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Approve only" })).toBeEnabled();
  });

  it("keeps the line endings of a file, and knows when nothing changed", async () => {
    mocks.planDocuments.mockResolvedValue(files(prd({ content: "# A\r\n\r\nb" })));
    mocks.planSaveDocument.mockResolvedValue(prd({ version: 2 }));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Edit" }));
    await userEvent.type(await box(), "x{Backspace}");
    expect(screen.getByRole("button", { name: "Approve only" })).toBeEnabled();
    await userEvent.type(await box(), "x");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(mocks.planSaveDocument).toHaveBeenCalledWith("p1", "prd", "# A\r\n\r\nbx", 1);
  });

  it("keeps the plan and the editor when reading it again fails", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Edit" }));
    await userEvent.type(await box(), "!");
    mocks.planDocuments.mockRejectedValue({ code: "file", message: "busy", details: null });
    await focusWindow();
    expect(mocks.planDocuments.mock.calls.length).toBeGreaterThan(1);
    expect(screen.getByRole("textbox", { name: "PRD.md" })).toBeInTheDocument();
  });

  it("renames the approved tasks with the prefix of the project", async () => {
    mocks.planGet.mockResolvedValue(approved);
    mocks.planApproved.mockResolvedValue(milestones);
    show();
    await screen.findByText("BIL-49");
    mocks.projectFoundCommands.mockResolvedValue({ build: [], test: [], lint: [], contract: [], setup: [] });
    await userEvent.click(screen.getByRole("tab", { name: "Settings" }));
    await userEvent.click(await screen.findByRole("button", { name: "Edit project" }));
    const prefix = await screen.findByLabelText("Task prefix");
    await userEvent.clear(prefix);
    await userEvent.type(prefix, "INV");
    mocks.projectUpdate.mockResolvedValue({ ...aProject("p1", "w1", "billing-api", "draft"), key_prefix: "INV" });
    mocks.planApproved.mockResolvedValue([{ ...milestones[0]!, tasks: [aTask("INV-49", "Read", "todo")] }]);
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await userEvent.click(screen.getByRole("link", { name: "Back to the plan" }));
    expect(await screen.findByText("INV-49")).toBeInTheDocument();
  });

  it("never shows the tasks of the last plan as those of the new one", async () => {
    const medium: PlanDraft = { ...sized, size: "medium", questions: null, roadmap_at: 30 };
    mocks.planGet.mockResolvedValue(approved);
    mocks.planApproved.mockResolvedValueOnce(milestones).mockReturnValue(new Promise(() => {}));
    show();
    await screen.findByText("BIL-49");
    await userEvent.click(screen.getByRole("button", { name: "Plan another request" }));
    mocks.planSizeRequest.mockResolvedValueOnce(medium);
    await userEvent.type(await screen.findByRole("textbox", { name: /What do you want/ }), "Dark theme");
    await take("Other ways", /^Size this request/);
    await userEvent.click(await screen.findByRole("button", { name: "Continue to the tasks" }));
    mocks.planApprove.mockResolvedValueOnce({ ...medium, approved_at: 99 });
    await userEvent.click(await screen.findByRole("button", { name: "Approve only" }));
    await screen.findByRole("heading", { name: "Your tasks are saved" });
    expect(screen.queryByText("BIL-49")).not.toBeInTheDocument();
  });

  it("says which answer was lost, also when another one was given after it", async () => {
    const two = (answer?: string): PlanDraft => ({
      ...sized,
      questions: [1, 2].map((n) => ({
        answer: n === 2 ? answer : undefined,
        asked: { question: `Q${n}?`, options: [`a${n}`, `b${n}`], default_option: `a${n}` },
      })),
    });
    mocks.planGet.mockResolvedValue(two());
    let fail!: (error: object) => void;
    mocks.planAnswer.mockReturnValueOnce(new Promise((_, reject) => (fail = reject))).mockResolvedValueOnce(two("b2"));
    show();
    await userEvent.click(await screen.findByRole("radio", { name: "b1" }));
    await userEvent.click(screen.getByRole("radio", { name: "b2" }));
    mocks.planGet.mockResolvedValue(two("b2"));
    await act(async () => fail({ code: "storage", message: "The disk is full.", details: null }));
    expect(await screen.findByRole("alert")).toHaveTextContent("The answer to question 1 was not saved. The disk is full.");
  });

  it("still explains a run that failed while the user was elsewhere", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      mocks.planGet.mockResolvedValue(sized);
      let fail!: (error: object) => void;
      mocks.planWriteDocuments.mockReturnValueOnce(new Promise((_, reject) => (fail = reject)));
      show();
      await user.click(await screen.findByRole("button", { name: /Write the plan/ }));
      await user.click(screen.getByRole("tab", { name: "Overview" }));
      await act(async () => fail({ code: "run_failed", message: "Reached the limit.", details: null }));
      expect(toast.error).toHaveBeenCalledWith("billing-api: Could not write the documents. See its Plan tab.");
      await act(async () => vi.advanceTimersByTimeAsync(6 * 60_000));
      await user.click(screen.getByRole("tab", { name: "Plan" }));
      expect(await screen.findByRole("alert")).toHaveTextContent("Reached the limit.");
    } finally {
      vi.useRealTimers();
    }
  });

  it("can stop a run it does not know, after the window was loaded again", async () => {
    mocks.planGet.mockResolvedValue(sized);
    const busy = { code: "busy", message: "This project is already being planned.", details: null };
    mocks.planWriteDocuments.mockRejectedValue(busy);
    show();
    await userEvent.click(await screen.findByRole("button", { name: /Write the plan/ }));
    await userEvent.click(await screen.findByRole("button", { name: "Stop that run" }));
    expect(mocks.planCancel).toHaveBeenCalledWith("p1");
  });

  it("says that a new request replaces the one being planned", async () => {
    renderWithProviders(<ProjectScreen />, { route: "/p/p1", path: "/p/:id/:tab?" });
    expect(await screen.findByText(/replaces the request you are planning/)).toBeInTheDocument();
  });
});
