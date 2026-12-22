import { useState } from "react";
import type { ApprovedMilestone, PlanDraft, Project, Task } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Section } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { useApprovedPlan, useRunTask, useTaskRunState } from "@/queries/hooks";
import { usePlanning } from "@/stores/planning";
import { StepTitle } from "./Progress";
import { TaskRow } from "./TaskRow";
import { TrustDialog } from "./TrustDialog";

const isActive = ({ status }: Task) => status === "in_progress" || status === "verifying";
const isOver = ({ status }: Task) => status === "done" || status === "skipped";

/** True when nothing but a click is missing. */
function canStart(task: Task, all: Task[]): boolean {
  if (isActive(task) || isOver(task) || task.status === "blocked") return false;
  return all.every((other) => !task.depends_on.includes(other.id) || isOver(other));
}

function Milestones({ project, plan }: { project: Project; plan: ApprovedMilestone[] }) {
  const run = useRunTask(project.id);
  const latest = useTaskRunState(project.id);
  /** The task that waits for the user's trust. */
  const [asking, setAsking] = useState<string | null>(null);
  const all = plan.flatMap((m) => m.tasks);
  const started = latest?.status === "pending" ? latest.taskId : null;
  const busy = started !== null || all.some(isActive);
  const start = (id: string) => (project.trusted_at ? run.mutate(id) : setAsking(id));
  return (
    <>
      {plan.map((m, i) => (
        <Section key={m.milestone.id} title={`Milestone ${i + 1}: ${m.milestone.title}`}>
          <ul>
            {m.tasks.map((task) => (
              <TaskRow
                key={task.id}
                task={task}
                running={started === task.id || isActive(task)}
                onRun={!busy && canStart(task, all) ? () => start(task.id) : undefined}
              />
            ))}
          </ul>
        </Section>
      ))}
      {asking && (
        <TrustDialog
          project={project}
          onClose={() => setAsking(null)}
          onTrusted={() => {
            setAsking(null);
            run.mutate(asking);
          }}
        />
      )}
    </>
  );
}

/** The approved plan: its tasks with their keys, one of which can be run at a time. */
export function ApprovedStep({ project, draft }: { project: Project; draft: PlanDraft }) {
  const showView = usePlanning((s) => s.showView);
  const plan = useApprovedPlan(project.id);
  const branch = plan.data?.[0]?.milestone.branch;
  const show = (view: "documents" | "request") => () => showView(project.id, view);
  return (
    <div className="flex max-w-[800px] min-w-0 flex-col gap-6">
      <div className="flex min-w-0 flex-col gap-2">
        <StatusLabel status="done">Plan approved</StatusLabel>
        <StepTitle className="text-2xl">Your tasks are saved</StepTitle>
        <p className="text-fg2">
          Run them one by one. Each becomes one checked commit{branch && ` on the branch ${branch}`}. Your own files and
          branches stay as they are.
        </p>
      </div>
      {plan.data ? (
        <Milestones project={project} plan={plan.data} />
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
