import type { ReactNode } from "react";
import { Link } from "react-router";
import type { ProjectSummary, Task, WorkItem } from "@/bindings";
import { LinkButton } from "@/components/Button";
import { MarkdownLine } from "@/components/Markdown";
import { Section, SectionEmpty } from "@/components/Section";
import { StatusDot, StatusLabel, type Status } from "@/components/Status";
import { formatAge, formatTokens } from "@/lib/format";
import { taskPath } from "@/lib/tasks";
import { useTaskRuns } from "@/stores/tasks";
import { Elapsed } from "../project/plan/Progress";
import { tokensOf } from "../project/task/runs";

/** "attempt 2, checking". */
export function useStepText(task: Task): string {
  const run = useTaskRuns((s) => s.runs[task.id]);
  const attempt = `attempt ${run?.attempt ?? task.attempts + 1}`;
  return run ? `${attempt}, ${run.step}` : attempt;
}

/** A task that runs, on Home. */
export function RunningRow({ item: { task, project, run } }: { item: WorkItem }) {
  const progress = useTaskRuns((s) => s.runs[task.id]);
  const step = useStepText(task);
  return (
    <li>
      <Link className="li rowbtn gap-4" to={taskPath(task)}>
        <b className="w-20 shrink-0 truncate">{task.key}</b>
        <span className="min-w-0 flex-1">
          <span className="block truncate">
            <MarkdownLine text={task.title} />
          </span>
          <span className="block truncate text-xs text-fg3">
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
        <span className="block truncate">{title}</span>
        <span className="block truncate text-xs text-fg3" title={note}>
          {note}
        </span>
      </span>
      {action}
    </li>
  );
}

/** Plans that wait for approval, and tasks that go on only when the user decides. `items` is missing until they are read. */
export function NeedsYou({ items, projects }: { items: WorkItem[] | undefined; projects: ProjectSummary[] }) {
  const plans = projects.filter((s) => s.project.status === "awaiting_approval");
  const count = plans.length + (items?.length ?? 0);
  return (
    <Section title="Needs you" note={count || undefined}>
      {items && count === 0 && <SectionEmpty>Approvals and tasks that got stuck will wait for you here.</SectionEmpty>}
      <ul>
        {plans.map(({ project: p }) => (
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
                {task.key} <MarkdownLine text={task.title} />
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
