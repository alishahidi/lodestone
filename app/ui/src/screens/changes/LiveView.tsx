import { Link } from "react-router";
import type { ChangePart, ChangeSet, Project, ProjectSummary, WorkItem } from "@/bindings";
import { DecideButton, LinkButton } from "@/components/Button";
import { ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { MarkdownLine } from "@/components/Markdown";
import { StatusLabel } from "@/components/Status";
import { errorMessage } from "@/lib/errors";
import { hasSession, isActive, isOver, needsPerson, taskPath } from "@/lib/tasks";
import { useChangeStart, useChangeWork, useStartChange } from "@/queries/changes";
import { Pane } from "@/screens/live/Pane";
import { Panes } from "@/screens/live/Panes";
import { useTrustAll } from "@/screens/project/plan/useTrustFirst";
import { Together } from "./Together";
import { changing, isFinished, isReviewed, nameIn, projectsOf, waitsFor } from "./words";

interface Around {
  change: ChangeSet;
  projects: ProjectSummary[];
}

/** Why nobody works on a task now, and what the user can do about it. */
function Rest({ item: { task }, part, project, change, projects }: Around & { item: WorkItem; part: ChangePart; project: Project | undefined }) {
  if (task.status === "done") {
    return (
      <>
        {task.summary && (
          <p>
            <MarkdownLine text={task.summary} />
          </p>
        )}
        <p className="text-fg2">{task.commit_sha ? "Its work is in the folder of the project." : task.status_reason || "No file was changed."}</p>
      </>
    );
  }
  if (task.status === "skipped") return <p className="text-fg2">{task.status_reason || "You skipped it."}</p>;
  if (needsPerson(task)) {
    return (
      <>
        <p>{task.status_reason || "It goes on only when you decide."}</p>
        <Link className="lk self-start" to={taskPath(task)}>
          Decide what to do with {task.key}
        </Link>
      </>
    );
  }
  const waits = waitsFor(part, change, (id) => nameIn(projects, id));
  if (waits) return <p className="text-fg2">{waits}</p>;
  if (change.started_at == null) return <p className="text-fg2">Not started yet.</p>;
  if (project?.status === "running") return <p className="text-fg2">{project.status_reason || "It starts as soon as there is a place for it."}</p>;
  return <p className="text-fg2">{project?.status_reason || "Its project is not at work."}</p>;
}

/** Starts what is left, or goes on with it. Nothing while every project with a task that is left is at work. */
function Start({ change, items, projects }: Around & { items: WorkItem[] }) {
  const start = useStartChange(change.id);
  const last = useChangeStart(change.id);
  const left = items.filter(({ task }) => !isOver(task));
  const own = projectsOf(changing(change).filter((p) => left.some(({ task }) => task.id === p.task?.id)), projects);
  const { withTrust, dialog } = useTrustAll(own);
  // A task that needs a person is decided in its own drawer, and its project goes on then.
  const idle = own.filter((p) => p.status !== "running" && left.some(({ task }) => task.project_id === p.id && !needsPerson(task)));
  const isBusy = last?.status === "pending";
  const isNew = change.started_at == null;
  const canStart = (isNew ? own : idle).length > 0;
  return (
    <>
      {last?.error != null && !isBusy && own.length > 0 && (
        <p role="alert" className="w-full text-failed [overflow-wrap:anywhere]">
          {errorMessage(last.error)}
        </p>
      )}
      {(canStart || isBusy) && (
        <>
          {!isNew && !isBusy && <span className="text-fg2">Not at work: {idle.map((p) => p.name).join(", ")}</span>}
          <DecideButton variant="primary" className="ml-auto" busy={isBusy} onDecide={() => withTrust(() => start.mutate())}>
            {isNew ? "Start" : "Go on"}
          </DecideButton>
        </>
      )}
      {dialog}
    </>
  );
}

/** What there is to say about all the tasks together. */
function summary(change: ChangeSet, items: WorkItem[]): string {
  const tasks = items.map((i) => i.task);
  if (tasks.length === 0) return "All of its tasks were deleted.";
  if (isReviewed(change)) return "Nothing is left to do.";
  if (tasks.every(isOver)) return "Nothing is left to do. Look at the work, then approve it or roll it back.";
  if (tasks.some(needsPerson)) return "A task needs you.";
  if (tasks.some(isActive)) return "Each project gets its part into its own folder. You can send a message to a task while it works.";
  return change.started_at == null ? "The tasks are on the boards of their projects. Start them all together here." : "No task runs now.";
}

/** The tasks of an approved change set side by side, in the order they run. */
export function LiveView({ change, projects }: Around) {
  const work = useChangeWork(change.id);
  if (!work.data) {
    if (work.isError) return <ErrorState title="Could not load its tasks" error={work.error} onRetry={() => void work.refetch()} />;
    return <LoadingState as="panes" label="Loading its tasks" rows={8} />;
  }
  const { items, asks } = work.data;
  const parts = changing(change);
  const gone = parts.filter((p) => !p.task).map((p) => nameIn(projects, p.project_id));
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-4">
      <OldData title="Could not load its tasks again" query={work} />
      <div className="flex min-h-8 min-w-0 flex-wrap items-center gap-x-4 gap-y-2">
        <p className="min-w-0 text-fg2" role="status">
          {summary(change, items)}
        </p>
        <Start change={change} items={items} projects={projects} />
        {isFinished(change) && (
          <LinkButton variant="primary" className="ml-auto" to={{ search: "?step=review" }} replace>
            {isReviewed(change) ? "Open the review" : "Finish and review"}
          </LinkButton>
        )}
      </div>
      {gone.length > 0 && (
        <p className="text-fg2">
          <StatusLabel status="skipped">deleted</StatusLabel> The task in {gone.join(", ")}
        </p>
      )}
      {items.length > 0 && items.every(({ task }) => isOver(task)) && <Together changeId={change.id} work={work.data} projects={projects} />}
      {items.length > 0 && (
        <Panes layout="side">
          {items.map((item) => {
            const { task } = item;
            const part = parts.find((p) => p.task?.id === task.id);
            const project = projects.find((p) => p.project.id === task.project_id)?.project;
            const rest = part && !hasSession(task) && <Rest item={item} part={part} project={project} change={change} projects={projects} />;
            return <Pane key={task.id} item={item} asks={asks.filter((a) => a.task_id === task.id)} rest={rest} />;
          })}
        </Panes>
      )}
    </div>
  );
}
