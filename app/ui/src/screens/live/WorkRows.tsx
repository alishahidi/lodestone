import type { ReactNode } from "react";
import { Link } from "react-router";
import type { Task, WorkItem, WorkNow } from "@/bindings";
import { LinkButton } from "@/components/Button";
import { MarkdownLine } from "@/components/Markdown";
import { Section, SectionEmpty } from "@/components/Section";
import { StatusDot, StatusLabel, type Status } from "@/components/Status";
import { formatAge, formatTokens } from "@/lib/format";
import { taskPath } from "@/lib/tasks";
import { finishedId, finishedPath, waitingIn } from "@/lib/waiting";
import { useLater } from "@/stores/later";
import { useTaskRuns } from "@/stores/tasks";
import { mergeText } from "../needs/NeedsBand";
import { Elapsed } from "../project/plan/Progress";
import { tokensOf } from "../project/task/runs";

/** "attempt 2, checking". */
export function useStepText(task: Task): string {
  const run = useTaskRuns((s) => s.runs[task.id]);
  const attempt = `attempt ${run?.attempt ?? task.attempts + 1}`;
  // Where it was when it was paused says nothing any more.
  return run && task.status !== "paused" ? `${attempt}, ${run.step}` : attempt;
}

/** A task that runs, on Home. */
export function RunningRow({ item: { task, project, run } }: { item: WorkItem }) {
  const latest = useTaskRuns((s) => s.runs[task.id]);
  // How it went before the pause is over.
  const progress = task.status === "paused" ? undefined : latest;
  const step = useStepText(task);
  return (
    <li>
      <Link className="li rowbtn gap-4" to={taskPath(task)}>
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

function Need({ status, title, note, action }: { status: Status; title: ReactNode; note: string; action: ReactNode }) {
  return (
    <li className="li">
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

/**
 * Commands that wait to be allowed, plans that wait for approval or to be merged, and tasks that go on only when the user
 * decides. `work` is missing until it is read. A plan with "Not now" stays, but does not count.
 */
export function NeedsYou({ work }: { work: WorkNow | undefined }) {
  const items = work?.needs_you;
  const plans = work?.plans ?? [];
  const asks = work?.asks ?? [];
  const finished = work?.finished ?? [];
  const later = useLater((s) => s.plans);
  const count = work ? waitingIn(work, later).length : 0;
  return (
    <Section title="Needs you" note={count || undefined}>
      {items && count + finished.length === 0 && <SectionEmpty>Approvals and tasks that got stuck will wait for you here.</SectionEmpty>}
      <ul>
        {asks.map((a) => (
          <Need
            key={a.id}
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
        {items?.map(({ task, project }) => (
          <Need
            key={task.id}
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
        {finished.map((plan) => (
          <Need
            key={finishedId(plan)}
            status="completed"
            title={`A ${plan.request_id ? "request" : "plan"} is finished`}
            note={`${plan.project}${later.includes(finishedId(plan)) ? ", not now" : ""}. ${mergeText(plan)}`}
            action={
              <LinkButton to={finishedPath(plan)} aria-label={`Look at the finished ${plan.request_id ? "request" : "plan"} of ${plan.project}`}>
                Look at it
              </LinkButton>
            }
          />
        ))}
      </ul>
    </Section>
  );
}

/** The latest commits of all projects. */
export function RecentCommits({ items }: { items: WorkItem[] | undefined }) {
  return (
    <Section title="Recent commits">
      {items?.length === 0 && <SectionEmpty>Commits from finished tasks will be listed here.</SectionEmpty>}
      <ul>
        {items?.map(({ task, project }) => (
          <li key={task.id}>
            <Link className="li rowbtn" to={taskPath(task)} title={`${task.key} in ${project}`}>
              <span className="shrink-0 text-accent">{task.commit_sha?.slice(0, 7)}</span>
              <span className="min-w-0 flex-1 truncate">
                <MarkdownLine text={task.title} />
              </span>
              <span className="shrink-0 text-xs text-fg3">{formatAge(task.updated_at)}</span>
            </Link>
          </li>
        ))}
      </ul>
    </Section>
  );
}
