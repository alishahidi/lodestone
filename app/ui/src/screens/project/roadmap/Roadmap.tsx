import { useState } from "react";
import { Link } from "react-router";
import type { Project, Task } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { MarkdownLine } from "@/components/Markdown";
import { Section } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { isOver } from "@/lib/tasks";
import { partsOf, spanWords, type Part } from "@/lib/timeline";
import { useNow } from "@/lib/useNow";
import { useBoard, useTaskTimes } from "@/queries/hooks";
import { OpenTask } from "../task/OpenTask";
import { Timeline } from "./Timeline";

/** How many tasks of a milestone show before the user asks for all. */
const SHOWN = 4;

function TaskLine({ task, path }: { task: Task; path: string }) {
  return (
    <li>
      <Link className="li rowbtn" to={`${path}?task=${task.id}`}>
        <b className="w-16 shrink-0">{task.key}</b>
        <span className="min-w-0 flex-1 truncate" title={task.title}>
          <MarkdownLine text={task.title} />
        </span>
        <StatusLabel status={task.status} className="shrink-0" />
      </Link>
    </li>
  );
}

function PartTasks({ part, path, now }: { part: Part; path: string; now: number }) {
  const [all, setAll] = useState(false);
  // What is left to do says the most, so it comes first.
  const tasks = [...part.tasks.filter((t) => !isOver(t)), ...part.tasks.filter(isOver)];
  const more = tasks.length - SHOWN;
  return (
    <Section title={part.title} note={spanWords(part.span, now)} action={`${part.tasks.filter(isOver).length} of ${part.tasks.length}`}>
      <ul>
        {(all ? tasks : tasks.slice(0, SHOWN)).map((t) => (
          <TaskLine key={t.id} task={t} path={path} />
        ))}
      </ul>
      {more > 0 && (
        <Button variant="quiet" className="-ml-3" aria-expanded={all} onClick={() => setAll(!all)}>
          {all ? "Show fewer" : `Show ${more} more`}
        </Button>
      )}
    </Section>
  );
}

/** The milestones: when each was really worked on, and its tasks. Nothing here is a forecast. */
export function Roadmap({ project }: { project: Project }) {
  const board = useBoard(project.id);
  const times = useTaskTimes(project.id);
  const now = useNow();
  const failed = [board, times].find((q) => q.isError && !q.data);
  if (failed) {
    return <ErrorState title="Could not load the roadmap" error={failed.error} onRetry={() => void failed.refetch()} />;
  }
  if (!board.data || !times.data) return <LoadingState as="list" label="Loading the roadmap" rows={8} />;
  const { milestones, tasks } = board.data;
  const parts = partsOf(milestones, tasks, times.data);
  if (parts.length === 0) {
    return (
      <EmptyState
        text="No milestones yet. Approve a plan and its roadmap appears here."
        action={
          <LinkButton variant="primary" to={`/p/${project.id}/plan`}>
            Open Plan
          </LinkButton>
        }
      />
    );
  }
  const path = `/p/${project.id}/roadmap`;
  const old = [board, times].find((q) => q.isError);
  return (
    <div className="flex min-w-0 flex-col gap-6">
      {old && <OldData title="Could not read the roadmap again" query={old} />}
      <Timeline parts={parts} now={now} />
      <div className="cols grid-cols-[repeat(2,minmax(0,1fr))] gap-x-10 gap-y-6">
        {parts.map((p) => (
          <PartTasks key={p.id} part={p} path={path} now={now} />
        ))}
      </div>
      <OpenTask tasks={tasks} path={path} />
    </div>
  );
}
