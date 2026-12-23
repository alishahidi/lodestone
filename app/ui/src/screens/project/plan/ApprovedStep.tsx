import type { PlanDraft, Project, Task } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Section } from "@/components/Section";
import { Segmented } from "@/components/Segmented";
import { StatusLabel, type Status } from "@/components/Status";
import { errorMessage } from "@/lib/errors";
import { isActive, isOver, isResearch } from "@/lib/tasks";
import { useApprovedPlan, useHealth, useProjectSettings, useStartProject, useStopProject, useWorkError } from "@/queries/hooks";
import { usePlanning } from "@/stores/planning";
import { StepTitle } from "./Progress";
import { TaskRow } from "./TaskRow";
import { useTrustFirst } from "./useTrustFirst";

interface State {
  status: Status;
  word: string;
  title: string;
  text: string;
}

/** Where the work is, in words. */
function describe(project: Project, tasks: Task[], branch: string | undefined): State {
  const isFound = tasks.some(isResearch);
  const isOnlyFound = isFound && tasks.every(isResearch);
  const on = branch ? ` on the branch ${branch}` : "";
  const found = "What research finds out becomes a document that you can read on the Overview.";
  const changes = isFound ? `Each task that changes code becomes one checked commit${on}.` : `Each task becomes one checked commit${on}.`;
  const commits = isOnlyFound ? found : isFound ? `${changes} ${found}` : changes;
  const yours = "Your own files and branches stay as they are.";
  if (project.status === "running") {
    const text = `${commits} You are only asked when a decision is yours.`;
    return { status: "running", word: "Running", title: "Work has started", text };
  }
  if (tasks.length > 0 && tasks.every((t) => t.status === "skipped")) {
    return { status: "skipped", word: "Plan over", title: "All tasks were skipped", text: `Nothing was changed. ${yours}` };
  }
  if (tasks.length > 0 && tasks.every(isOver)) {
    const read = "What research found out is on the Overview.";
    const look = `Look at the commits${on}, and merge them when you like them.`;
    const text = [!isOnlyFound && look, isFound && read, yours].filter(Boolean).join(" ");
    return { status: "done", word: "Plan done", title: "All tasks are done", text };
  }
  if (project.status === "paused") {
    const active = tasks.filter(isActive).map((t) => t.key);
    const finish = active.length === 1 ? "finishes" : "finish";
    const rest = active.length > 0 && `${active.join(" and ")} ${finish} first. No other task starts.`;
    const text = [project.status_reason, rest].filter(Boolean).join(" ") || "No task runs.";
    return { status: "paused", word: "Paused", title: "Work is paused", text };
  }
  return { status: "done", word: "Plan approved", title: "Your tasks are saved", text: `${commits} ${yours}` };
}

/** Stops the tasks that still run. Mounted only while some do, so "Stopping" is forgotten after it. */
function StopNow({ projectId }: { projectId: string }) {
  const stop = useStopProject(projectId);
  const stopping = stop.isPending || stop.isSuccess;
  return (
    <Button disabled={stopping} onClick={() => stop.mutate(undefined)}>
      {stopping ? "Stopping" : "Stop now"}
    </Button>
  );
}

const counts = [1, 2, 3].map((n) => ({ value: String(n), label: String(n) }));

function AtOnce({ project }: { project: Project }) {
  const save = useProjectSettings(project);
  const now = String(project.settings.concurrency ?? 1);
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-2">
      <span className="text-fg2">Tasks at once</span>
      <Segmented
        label="Tasks at once"
        options={counts}
        value={now}
        onChange={(n) => save.mutate({ concurrency: Number(n) })}
      />
      {save.error && <span role="alert">{errorMessage(save.error)}</span>}
    </span>
  );
}

/** What the user can do about the work. "Pause project" is in the header, on every tab. */
function Controls({ project, tasks }: { project: Project; tasks: Task[] }) {
  const start = useStartProject(project.id);
  const claudeMissing = useHealth().data?.claude.found === false;
  const { withTrust, dialog } = useTrustFirst(project);
  const paused = project.status === "paused";
  if (tasks.every(isOver)) return null;
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-4">
      {project.status !== "running" && (
        <Button
          variant="primary"
          disabled={start.isPending || claudeMissing}
          title={claudeMissing ? "Claude Code is not found" : undefined}
          onClick={() => withTrust(() => start.mutate(undefined))}
        >
          {paused ? "Resume" : "Start"}
        </Button>
      )}
      {tasks.some(isActive) && <LinkButton to={`/w/${project.workspace_id}/live`}>Watch live</LinkButton>}
      {paused && tasks.some(isActive) && <StopNow projectId={project.id} />}
      <AtOnce project={project} />
      {dialog}
    </div>
  );
}

/** The approved plan: whether it is worked on, and its tasks with their keys. */
export function ApprovedStep({ project, draft }: { project: Project; draft: PlanDraft }) {
  const showView = usePlanning((s) => s.showView);
  const plan = useApprovedPlan(project.id);
  const error = useWorkError(project.id);
  const tasks = plan.data?.flatMap((m) => m.tasks) ?? [];
  const state = describe(project, tasks, plan.data?.[0]?.milestone.branch);
  const show = (view: "documents" | "request") => () => showView(project.id, view);
  return (
    <div className="flex max-w-[800px] min-w-0 flex-col gap-6">
      <div className="flex min-w-0 flex-col gap-2">
        <StatusLabel status={state.status}>{state.word}</StatusLabel>
        {/* A new title takes the focus of the button that is gone. */}
        <StepTitle key={state.title} className="text-2xl">
          {state.title}
        </StepTitle>
        <p className="text-fg2 [overflow-wrap:anywhere]">{state.text}</p>
      </div>
      {error != null && <ErrorState title="That did not work" error={error} />}
      {plan.data && <Controls project={project} tasks={tasks} />}
      {plan.data ? (
        plan.data.map(({ milestone, tasks: some }, i) => (
          <Section key={milestone.id} title={`Milestone ${i + 1}: ${milestone.title}`}>
            <ul>
              {some.map((task) => (
                <TaskRow key={task.id} task={task} />
              ))}
            </ul>
          </Section>
        ))
      ) : plan.isError ? (
        <ErrorState title="Could not load the tasks" error={plan.error} onRetry={() => plan.refetch()} />
      ) : (
        <LoadingState label="Loading the tasks" rows={6} />
      )}
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        {draft.size === "large" && <Button onClick={show("documents")}>Read the documents</Button>}
        <Button variant="quiet" onClick={show("request")}>
          Plan another request
        </Button>
      </div>
    </div>
  );
}
