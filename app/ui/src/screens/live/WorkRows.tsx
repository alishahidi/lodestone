import type { ReactNode } from "react";
import { Link } from "react-router";
import type { Task, WalkView, WorkItem, WorkNow } from "@/bindings";
import { LinkButton } from "@/components/Button";
import { LoadingState } from "@/components/Feedback";
import { MarkdownLine } from "@/components/Markdown";
import { MovingList } from "@/components/MovingList";
import { Section, SectionEmpty } from "@/components/Section";
import { StatusDot, StatusLabel, type Status } from "@/components/Status";
import { formatAge, formatTokens } from "@/lib/format";
import { taskPath } from "@/lib/tasks";
import { waitingIn, walksWaiting } from "@/lib/waiting";
import { progressOf, requestPath, titleOf } from "@/lib/walks";
import { useTaskRuns } from "@/stores/tasks";
import { Elapsed } from "../project/plan/Progress";
import { tokensOf } from "../project/task/runs";
import { useTaskMenu } from "@/screens/project/task/taskMenu";

/** "attempt 2, checking". */
export function useStepText(task: Task): string {
  const run = useTaskRuns((s) => s.runs[task.id]);
  const attempt = `attempt ${run?.attempt ?? task.attempts + 1}`;
  // Where it was when it was paused says nothing any more.
  return run && task.status !== "paused" ? `${attempt}, ${run.step}` : attempt;
}

/** A task that runs, on the overview. */
export function RunningRow({ item: { task, project, run } }: { item: WorkItem }) {
  const latest = useTaskRuns((s) => s.runs[task.id]);
  // How it went before the pause is over.
  const progress = task.status === "paused" ? undefined : latest;
  const step = useStepText(task);
  const menu = useTaskMenu();
  return (
    <li data-move={task.id}>
      <Link {...menu(task)} className="li rowbtn gap-4" to={taskPath(task)}>
        <b dir="auto" className="w-20 shrink-0 truncate">{task.key}</b>
        <span className="min-w-0 flex-1">
          <span dir="auto" className="block truncate">
            <MarkdownLine text={task.title} />
          </span>
          <span dir="auto" className="block truncate text-xs text-fg3">
            {project}, {step}
            {progress && ", "}
            <Elapsed run={progress} className="" />
          </span>
        </span>
        <StatusLabel status={task.status} className="w-28 shrink-0" />
        <span className="w-16 shrink-0 text-right">{run ? formatTokens(tokensOf(run)) : ""}</span>
      </Link>
    </li>
  );
}

function Need({ id, status, title, note, action }: { id: string; status: Status; title: ReactNode; note: string; action: ReactNode }) {
  return (
    <li data-move={id} className="li">
      <StatusDot status={status} />
      <span className="min-w-0 flex-1">
        <span dir="auto" className="block truncate">{title}</span>
        <span dir="auto" className="block truncate text-xs text-fg3" title={note}>
          {note}
        </span>
      </span>
      {action}
    </li>
  );
}

/** In the place of rows that are not read yet. "Running now" says why when they cannot be read. */
function Awaited({ isFailed, label }: { isFailed: boolean; label: string }) {
  return isFailed ? <SectionEmpty>It could not be read.</SectionEmpty> : <LoadingState as="list" label={label} rows={2} />;
}

/** Commands that wait to be allowed, plans that wait for approval, and tasks that go on only when the user decides. `work` is missing until it is read. */
export function NeedsYou({ work, walks = [], isFailed }: { work: WorkNow | undefined; /** Requests that are not over. */ walks?: WalkView[]; isFailed: boolean }) {
  const waiting = walksWaiting(walks);
  const items = work?.needs_you;
  const plans = work?.plans ?? [];
  const asks = work?.asks ?? [];
  const count = work ? waitingIn(work, walks).length : 0;
  const ids = [...asks.map((a) => a.id), ...plans.map((p) => p.id), ...waiting.map((v) => v.walk.id), ...(items ?? []).map((i) => i.task.id)];
  return (
    <Section title="Needs you" note={count || undefined}>
      {items && count === 0 && <SectionEmpty>Approvals and tasks that got stuck will wait for you here.</SectionEmpty>}
      {!work && <Awaited isFailed={isFailed} label="Loading what needs you" />}
      <MovingList ids={ids}>
        {asks.map((a) => (
          <Need
            key={a.id}
            id={a.id}
            status="needs_human"
            title={a.tool === "Bash" ? `${a.task_key} asks to run a command` : `${a.task_key} asks to use ${a.tool}`}
            note={`${a.project}: ${a.what}`}
            action={
              <LinkButton to={taskPath({ id: a.task_id, project_id: a.project_id })} aria-label={`Answer ${a.task_key}: ${a.what}`}>
                Answer
              </LinkButton>
            }
          />
        ))}
        {plans.map((p) => (
          <Need
            key={p.id}
            id={p.id}
            status="awaiting_approval"
            title="Approve the plan"
            note={p.name}
            action={
              <LinkButton to={`/p/${p.id}/plan`} aria-label={`Review the plan of ${p.name}`}>
                Review
              </LinkButton>
            }
          />
        ))}
        {waiting.map((view) => (
          <Need
            key={view.walk.id}
            id={view.walk.id}
            status="needs_human"
            title={<bdi>{titleOf(view.walk.request)}</bdi>}
            note={`${progressOf(view)}. ${view.walk.steps.find((s) => s.state === "needs_you")?.note ?? ""}`}
            action={
              <LinkButton to={requestPath(view)} aria-label={`Open the request: ${titleOf(view.walk.request)}`}>
                Open
              </LinkButton>
            }
          />
        ))}
        {items?.map(({ task, project }) => (
          <Need
            key={task.id}
            id={task.id}
            status={task.status}
            title={
              <>
                {task.key}{" "}
                <bdi>
                  <MarkdownLine text={task.title} />
                </bdi>
              </>
            }
            note={`${project}, waiting ${formatAge(task.updated_at)}${task.status_reason ? `. ${task.status_reason}` : ""}`}
            action={
              <LinkButton to={taskPath(task)} aria-label={`Open ${task.key}`}>
                Open
              </LinkButton>
            }
          />
        ))}
      </MovingList>
    </Section>
  );
}

/** The work that came into the folders of all projects last. */
export function RecentWork({ items, isFailed }: { items: WorkItem[] | undefined; isFailed: boolean }) {
  const menu = useTaskMenu();
  return (
    <Section title="Finished lately">
      {items?.length === 0 && <SectionEmpty>The work of finished tasks will be listed here.</SectionEmpty>}
      {!items && <Awaited isFailed={isFailed} label="Loading what finished lately" />}
      <MovingList ids={(items ?? []).map((i) => i.task.id)}>
        {items?.map(({ task, project }) => (
          <li key={task.id} data-move={task.id}>
            <Link {...menu(task)} className="li rowbtn" to={taskPath(task)} title={`${task.key} in ${project}`}>
              <span className="shrink-0 text-accent">{task.key}</span>
              <span className="min-w-0 flex-1 truncate">
                <MarkdownLine text={task.title} />
              </span>
              <span className="shrink-0 text-xs text-fg3">{formatAge(task.updated_at)}</span>
            </Link>
          </li>
        ))}
      </MovingList>
    </Section>
  );
}
