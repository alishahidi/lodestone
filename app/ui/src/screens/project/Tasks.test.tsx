import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ApprovedMilestone, PlanDraft, Project, Task, TaskProgressEvent, WorkChangedEvent } from "@/bindings";
import { useFollowWork } from "@/queries/hooks";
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
  projectStart: vi.fn(),
  projectGoOn: vi.fn(),
  projectPause: vi.fn(),
  projectStop: vi.fn(),
  projectUpdateSettings: vi.fn(),
  taskRetry: vi.fn(),
}));
const heard = vi.hoisted(() => ({
  tell: undefined as ((event: { payload: TaskProgressEvent }) => void) | undefined,
  changed: undefined as ((event: { payload: WorkChangedEvent }) => void) | undefined,
}));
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
    workChanged: {
      listen: (tell: typeof heard.changed) => {
        heard.changed = tell;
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
const project: Project = { ...aProject("p1", "w1", "billing-api"), trusted_at: 1 };
const running: Project = { ...project, status: "running" };
const paused: Project = { ...project, status: "paused" };
/** The project screen in an app that hears of the work. */
function Screen() {
  useFollowWork();
  return <ProjectScreen />;
}
const show = () => renderWithProviders(<Screen />, { route: "/p/p1/plan", path: "/p/:id/:tab?" });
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
    mocks.projectTrustInfo.mockResolvedValue({ commands: ["make test"], claude_settings: true, dev_server: "npm run dev", prompts: [] });
  });

  /** A command after which the project is like this. */
  const changesTo = (now: Project) => () => {
    mocks.projectGet.mockResolvedValue(now);
    return Promise.resolve(now);
  };
  /** What the backend says from now on, and that it changed. */
  const becomes = (now: Project, ...tasks: Task[]) => {
    mocks.projectGet.mockResolvedValue(now);
    mocks.planApproved.mockResolvedValue(plan(...tasks));
    act(() => heard.changed?.({ payload: { project_id: "p1" } }));
  };

  it("asks once whether the project is trusted, and says what it runs", async () => {
    mocks.projectGet.mockResolvedValue({ ...project, trusted_at: null });
    show();
    await userEvent.click(await button("Start"));
    const dialog = await screen.findByRole("dialog", { name: "Do you trust billing-api?" });
    expect(await within(dialog).findByText("make test")).toBeInTheDocument();
    expect(within(dialog).getByText("npm run dev")).toBeInTheDocument();
    expect(within(dialog).getByText(/its own Claude Code settings/)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Not now" }));
    expect(mocks.projectTrust).not.toHaveBeenCalled();
    expect(mocks.projectStart).not.toHaveBeenCalled();

    mocks.projectTrust.mockResolvedValue(project);
    mocks.projectStart.mockImplementation(changesTo(running));
    await userEvent.click(await button("Start"));
    await userEvent.click(await button("Trust and run"));
    await waitFor(() => expect(mocks.projectStart).toHaveBeenCalledWith("p1"));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("starts the work and shows how each task goes until all are done", async () => {
    mocks.projectStart.mockImplementation(changesTo(running));
    show();
    expect(await screen.findByRole("heading", { name: "Your tasks are saved" })).toBeInTheDocument();
    expect(await screen.findByText(/lodestone\/rates-7k2q/)).toBeInTheDocument();
    await userEvent.click(await button("Start"));
    expect(await screen.findByRole("heading", { name: "Work has started" })).toHaveFocus();
    becomes(running, task(1, { status: "in_progress" }), task(2));
    progress("working", 1, { kind: "editing", file: "rates.py" });
    expect(await screen.findByText(/changing rates.py/)).toBeInTheDocument();
    progress("checking", 2);
    expect(await screen.findByText("Checking the work, attempt 2")).toBeInTheDocument();

    const done = (n: number) => task(n, { status: "done", commit_sha: "4f1c2ab90d3e" });
    becomes(running, done(1), task(2, { status: "in_progress" }));
    expect(await screen.findByText("Commit 4f1c2ab")).toBeInTheDocument();
    becomes({ ...project, status: "completed" }, done(1), done(2));
    expect(await screen.findByRole("heading", { name: "All tasks are done" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Start|Resume/ })).not.toBeInTheDocument();
  });

  it("says why the work could not start", async () => {
    mocks.projectStart.mockRejectedValue({ code: "claude_missing", message: "Claude Code was not found.", details: null });
    show();
    await userEvent.click(await button("Start"));
    expect(await screen.findByRole("alert")).toHaveTextContent("Claude Code was not found.");
    expect(await button("Start")).toBeEnabled();
  });

  it("pauses, lets the running task finish or stops it, and resumes", async () => {
    const busy = task(1, { status: "in_progress" });
    mocks.projectGet.mockResolvedValue(running);
    mocks.planApproved.mockResolvedValue(plan(busy, task(2)));
    mocks.projectPause.mockImplementation(changesTo(paused));
    show();
    await userEvent.click(await button("Pause project"));
    expect(mocks.projectPause).toHaveBeenCalledWith("p1");
    expect(await screen.findByText(/BIL-1 finishes first/)).toBeInTheDocument();
    mocks.projectStop.mockImplementation(changesTo(paused));
    await userEvent.click(await button("Stop now"));
    expect(mocks.projectStop).toHaveBeenCalledWith("p1");
    expect(await button("Stopping")).toBeDisabled();
    becomes(paused, task(1, { status: "ready" }), task(2));
    await waitFor(() => expect(screen.queryByText(/finishes first/)).not.toBeInTheDocument());

    mocks.projectStart.mockImplementation(changesTo(running));
    await userEvent.click(await button("Resume project"));
    expect(mocks.projectStart).toHaveBeenCalledWith("p1");
    expect(await button("Pause project")).toHaveFocus();
  });

  it("says why the project is paused and why a task needs a person, and tries it again", async () => {
    mocks.projectGet.mockResolvedValue({ ...paused, status_reason: "BIL-1 needs you." });
    const human = task(1, { status: "needs_human", status_reason: "Tests: 1 failed" });
    mocks.planApproved.mockResolvedValue(plan(human, task(2)));
    mocks.taskRetry.mockResolvedValue(task(1, { status: "ready" }));
    mocks.projectGoOn.mockImplementation(changesTo(running));
    show();
    expect(await screen.findByText("BIL-1 needs you.")).toBeInTheDocument();
    expect(await screen.findByText("Tests: 1 failed")).toBeInTheDocument();
    await userEvent.click(await button("Try again BIL-1"));
    expect(mocks.taskRetry).toHaveBeenCalledWith("t1", "");
    await waitFor(() => expect(mocks.projectGoOn).toHaveBeenCalledWith("p1", "t1"));
  });

  it("chooses how many tasks run at once", async () => {
    mocks.projectUpdateSettings.mockResolvedValue({ ...project, settings: { concurrency: 3 } });
    show();
    const choice = await screen.findByRole("group", { name: "Tasks at once" });
    await userEvent.click(within(choice).getByRole("button", { name: "3" }));
    expect(mocks.projectUpdateSettings).toHaveBeenCalledWith("p1", { concurrency: 3 });
    await waitFor(() => expect(within(choice).getByRole("button", { name: "3" })).toHaveAttribute("aria-pressed", "true"));
  });
});
