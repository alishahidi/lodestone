import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ApprovedMilestone, PlanDraft, Task, TaskProgressEvent } from "@/bindings";
import { useTaskRuns } from "@/stores/tasks";
import { aProject, aSummary, healthy } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { ProjectScreen } from "./ProjectScreen";

const mocks = vi.hoisted(() => ({
  healthCheck: vi.fn(),
  projectGet: vi.fn(),
  projectList: vi.fn(),
  activityList: vi.fn(),
  planGet: vi.fn(),
  planApproved: vi.fn(),
  projectTrustInfo: vi.fn(),
  projectTrust: vi.fn(),
  taskRun: vi.fn(),
  taskStop: vi.fn(),
}));
const heard = vi.hoisted(() => ({ tell: undefined as ((event: { payload: TaskProgressEvent }) => void) | undefined }));
vi.mock("@/bindings", () => ({
  commands: mocks,
  events: {
    planProgress: { listen: () => Promise.resolve(() => {}) },
    taskProgress: {
      listen: (tell: typeof heard.tell) => {
        heard.tell = tell;
        return Promise.resolve(() => {});
      },
    },
  },
}));

const draft: PlanDraft = {
  project_id: "p1",
  request: "Rates",
  answer: { size: "medium", reasons: ["r"], tags: [], token_estimates: { small: 1, medium: 2, large: 3 } },
  size: "medium",
  roadmap_at: 30,
  approved_at: 50,
  created_at: 0,
  updated_at: 0,
};
const task = (n: number, change: Partial<Task> = {}): Task => ({
  id: `t${n}`,
  key: `BIL-${n}`,
  project_id: "p1",
  milestone_id: "m1",
  title: `Task ${n}`,
  description: "",
  tags: [],
  size: "s",
  scope_paths: [],
  context_files: [],
  acceptance_criteria: [],
  depends_on: n > 1 ? [`t${n - 1}`] : [],
  token_estimate: 0,
  token_budget: 0,
  status: "todo",
  attempts: 0,
  order: n,
  created_at: 50,
  updated_at: 50,
  ...change,
});
const plan = (...tasks: Task[]): ApprovedMilestone[] => [
  {
    milestone: {
      id: "m1",
      project_id: "p1",
      title: "Rates",
      goal: "",
      order: 0,
      branch: "lodestone/rates-7k2q",
      status: "todo",
      created_at: 50,
      updated_at: 50,
    },
    tasks,
  },
];
const project = { ...aProject("p1", "w1", "billing-api"), trusted_at: 1 };
const show = () => renderWithProviders(<ProjectScreen />, { route: "/p/p1/plan", path: "/p/:id/:tab?" });
const button = (name: string) => screen.findByRole("button", { name });
const progress = (step: TaskProgressEvent["step"], attempt = 1, activity: TaskProgressEvent["activity"] = null) =>
  act(() => heard.tell?.({ payload: { project_id: "p1", task_id: "t1", step, attempt, activity } }));

describe("The tasks of an approved plan", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    useTaskRuns.setState({ runs: {} });
    mocks.healthCheck.mockResolvedValue(healthy);
    mocks.projectGet.mockResolvedValue(project);
    mocks.projectList.mockResolvedValue([aSummary(project)]);
    mocks.activityList.mockResolvedValue([]);
    mocks.planGet.mockResolvedValue(draft);
    mocks.planApproved.mockResolvedValue(plan(task(1), task(2)));
    mocks.projectTrustInfo.mockResolvedValue({ commands: ["make test"], claude_settings: true, prompts: [] });
  });

  it("asks once whether the project is trusted, and says what it runs", async () => {
    mocks.projectGet.mockResolvedValue({ ...project, trusted_at: null });
    show();
    await userEvent.click(await button("Run BIL-1"));
    const dialog = await screen.findByRole("dialog", { name: "Do you trust billing-api?" });
    expect(await within(dialog).findByText("make test")).toBeInTheDocument();
    expect(within(dialog).getByText(/its own Claude Code settings/)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Not now" }));
    expect(mocks.projectTrust).not.toHaveBeenCalled();
    expect(mocks.taskRun).not.toHaveBeenCalled();

    mocks.projectTrust.mockResolvedValue(project);
    mocks.taskRun.mockReturnValue(new Promise(() => {}));
    await userEvent.click(await button("Run BIL-1"));
    await userEvent.click(await button("Trust and run"));
    await waitFor(() => expect(mocks.taskRun).toHaveBeenCalledWith("t1"));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("runs only what waits for nothing, one at a time, and shows how it goes", async () => {
    let end!: (task: Task) => void;
    mocks.taskRun.mockReturnValue(new Promise((resolve) => (end = resolve)));
    show();
    expect(await screen.findByText(/lodestone\/rates-7k2q/)).toBeInTheDocument();
    const run = await button("Run BIL-1");
    expect(screen.queryByRole("button", { name: "Run BIL-2" })).not.toBeInTheDocument();
    await userEvent.click(run);
    expect(await screen.findByText(/Preparing a folder/)).toBeInTheDocument();
    progress("working", 1, { kind: "editing", file: "rates.py" });
    expect(screen.getByText(/changing rates.py/)).toBeInTheDocument();
    progress("checking", 2);
    expect(screen.getByText("Checking the work, attempt 2")).toBeInTheDocument();

    const done = task(1, { status: "done", commit_sha: "4f1c2ab90d3e" });
    mocks.planApproved.mockResolvedValue(plan(done, task(2)));
    act(() => end(done));
    expect(await screen.findByText("Commit 4f1c2ab")).toBeInTheDocument();
    expect(await button("Run BIL-2")).toBeInTheDocument();
  });

  it("stops a task", async () => {
    let fail!: (error: object) => void;
    mocks.taskRun.mockReturnValue(new Promise((_, reject) => (fail = reject)));
    mocks.taskStop.mockResolvedValue(null);
    show();
    await userEvent.click(await button("Run BIL-1"));
    await userEvent.click(await button("Stop"));
    expect(mocks.taskStop).toHaveBeenCalledWith("p1");
    expect(await button("Stopping")).toBeDisabled();
    act(() => fail({ code: "cancelled", message: "The task was stopped.", details: null }));
    expect(await button("Run BIL-1")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("says why a task needs a person and tries it again", async () => {
    const human = task(1, { status: "needs_human", status_reason: "Tests: 1 failed" });
    mocks.planApproved.mockResolvedValue(plan(human));
    mocks.taskRun.mockRejectedValue({ code: "git", message: "Set your name in git first.", details: null });
    show();
    expect(await screen.findByText("Tests: 1 failed")).toBeInTheDocument();
    await userEvent.click(await button("Try again BIL-1"));
    expect(await screen.findByText("Set your name in git first.")).toBeInTheDocument();
  });

  it("can stop a task that was started before the window was loaded again", async () => {
    mocks.planApproved.mockResolvedValue(plan(task(1, { status: "in_progress" }), task(3, { depends_on: [] })));
    show();
    expect(await button("Stop")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Run/ })).not.toBeInTheDocument();
  });
});
