import { useMemo, useState } from "react";
import { Link } from "react-router";
import type { CriticalPath, Project, Task, TaskStatus } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { MAP_EDGE, MapLines } from "@/components/MapLines";
import { StatusDot, StatusLabel, statusWord } from "@/components/Status";
import { cn } from "@/lib/cn";
import { formatEstimate, plural } from "@/lib/format";
import { layOut, NODE } from "@/lib/linkMap";
import { edgesOf, relevantTasks, type TaskEdge } from "@/lib/taskGraph";
import { useBoard, useCriticalPath } from "@/queries/hooks";
import { OpenTask } from "../task/OpenTask";

/** In the order in which a task goes through them. */
const order: TaskStatus[] = ["done", "in_progress", "verifying", "paused", "with_you", "ready", "todo", "needs_human", "failed", "blocked", "skipped"];

/** "3 tasks one after the other, about 180k tokens left". */
function pathWords({ tasks, tokens }: CriticalPath): string {
  if (tasks.length === 0) return "Nothing is left to do.";
  return `Critical path: ${plural(tasks.length, "task")}${tokens > 0 ? `, about ${formatEstimate(tokens)} tokens left` : ""}`;
}

/** What the lines say, in words. */
function relations(task: Task, tasks: Task[], isCritical: boolean): string {
  const keys = (some: Task[]) => some.map((t) => t.key).join(", ");
  const needs = tasks.filter((t) => task.depends_on.includes(t.id));
  const blocks = tasks.filter((t) => t.depends_on.includes(task.id));
  const parts = [
    needs.length > 0 && `needs ${keys(needs)}`,
    blocks.length > 0 && `${keys(blocks)} ${blocks.length === 1 ? "waits" : "wait"} for it`,
    isCritical && "on the critical path",
  ];
  return parts.filter(Boolean).join("; ");
}

/** The boxes of the tasks and the lines between them. The lines are for the eyes only: each box says them in words. */
function TaskMap({ all, shown, edges, path, to }: { all: Task[]; shown: Task[]; edges: TaskEdge[]; path: string[]; to: string }) {
  const map = useMemo(() => layOut(shown.map((t) => t.id), edges), [shown, edges]);
  const places = new Map(map.nodes.map((n) => [n.id, n]));
  return (
    <section aria-label="Task dependencies" className="linkmap scroll">
      <div className="relative" style={{ width: map.width + 2 * MAP_EDGE, height: map.height + 2 * MAP_EDGE }}>
        <MapLines map={map} lines={map.lines.map((line, i) => ({ ...line, ...edges[i]! }))} isOn={(line) => line.isCritical} />
        <ul>
          {shown.map((task) => {
            const { x, y } = places.get(task.id) ?? { x: 0, y: 0 };
            const isCritical = path.includes(task.id);
            const title = task.title.replaceAll("`", "");
            return (
              <li key={task.id} className="absolute" style={{ left: x + MAP_EDGE, top: y + MAP_EDGE, ...NODE }}>
                <Link
                  to={`${to}?task=${task.id}`}
                  className={cn("gnode h-full w-full", isCritical && "critical")}
                  aria-label={[`${task.key}, ${title}, ${statusWord[task.status]}`, relations(task, all, isCritical)].filter(Boolean).join("; ")}
                  title={title}
                >
                  <span className="flex min-w-0 items-center gap-2">
                    <StatusDot status={task.status} />
                    <b dir="auto" className="truncate">{task.key}</b>
                  </span>
                  <span dir="auto" className="truncate text-xs text-fg2">{title}</span>
                </Link>
              </li>
            );
          })}
        </ul>
      </div>
    </section>
  );
}

function Tasks({ tasks, critical, to }: { tasks: Task[]; critical: CriticalPath; to: string }) {
  const [everything, setEverything] = useState(false);
  const shown = useMemo(() => (everything ? tasks : relevantTasks(tasks)), [everything, tasks]);
  const edges = useMemo(() => edgesOf(shown, critical.tasks), [shown, critical]);
  const hidden = tasks.length - relevantTasks(tasks).length;
  const present = new Set(shown.map((t) => t.status));
  return (
    <div className="flex min-w-0 flex-col gap-4">
      <div className="flex min-w-0 flex-wrap items-center gap-x-4 gap-y-2">
        {order.filter((s) => present.has(s)).map((s) => (
          <StatusLabel key={s} status={s} />
        ))}
        {hidden > 0 && (
          <Button variant="quiet" aria-pressed={everything} onClick={() => setEverything(!everything)}>
            {everything ? "Hide" : "Show"} {hidden} finished
          </Button>
        )}
        <span className="ml-auto flex min-w-0 items-center gap-2">
          {critical.tasks.length > 0 && <i aria-hidden className="h-[3px] w-6 shrink-0 bg-accent" />}
          {pathWords(critical)}
        </span>
      </div>
      <div className="border-t border-line pt-4">
        <TaskMap all={tasks} shown={shown} edges={edges} path={critical.tasks} to={to} />
      </div>
      {edges.some((e) => e.isFound) && <p className="text-xs text-fg2">A dashed line: the task waits because the milestone before its own must be over first.</p>}
    </div>
  );
}

/** What waits for what in a project, and the chain of tasks that decides how much is left. */
export function Graph({ project }: { project: Project }) {
  const board = useBoard(project.id);
  const critical = useCriticalPath(project.id);
  const failed = [board, critical].find((q) => q.isError && !q.data);
  if (failed) {
    return <ErrorState title="Could not load the graph" error={failed.error} onRetry={() => void failed.refetch()} />;
  }
  if (!board.data || !critical.data) return <LoadingState as="panes" label="Loading the graph" rows={8} />;
  const { tasks } = board.data;
  if (tasks.length === 0) {
    return (
      <EmptyState
        text="Tasks and what they wait for appear here once a plan is approved."
        action={
          <LinkButton variant="primary" to={`/p/${project.id}/plan`}>
            Open Plan
          </LinkButton>
        }
      />
    );
  }
  const path = `/p/${project.id}/graph`;
  const old = [board, critical].find((q) => q.isError);
  return (
    <div className="flex min-w-0 flex-col gap-4">
      {old && <OldData title="Could not read the graph again" query={old} />}
      <Tasks tasks={tasks} critical={critical.data} to={path} />
      <OpenTask tasks={tasks} path={path} />
    </div>
  );
}
