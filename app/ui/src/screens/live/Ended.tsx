import { useCallback, type RefObject } from "react";
import { Link } from "react-router";
import type { EndedTask, Task, WhatNext } from "@/bindings";
import { MarkdownLine } from "@/components/Markdown";
import { formatRelative } from "@/lib/format";
import { endOf } from "@/lib/live";
import { isResearch, needsPerson, taskPath } from "@/lib/tasks";
import { useNow } from "@/lib/useNow";
import { useOnScreen } from "@/lib/useOnScreen";
import { useEndedStore } from "@/stores/ended";

/** How it ended, in words. */
function How({ task }: { task: Task }) {
  if (needsPerson(task)) return <p>{task.status_reason || "It goes on only when you decide."}</p>;
  if (task.status === "skipped") return <p>{task.status_reason || "You skipped it."}</p>;
  if (!task.commit_sha) return <p>{task.status_reason || (isResearch(task) ? "Done. What it found out is on its Result tab." : "Done, without a change of files.")}</p>;
  return (
    <p>
      Done. Its commit is{" "}
      <Link className="lk" to={taskPath(task)} aria-label={`Commit ${task.commit_sha.slice(0, 7)} of ${task.key}`}>
        {task.commit_sha.slice(0, 7)}
      </Link>
      .
    </p>
  );
}

/** What comes next, in words. */
function Next({ next, projectId }: { next: WhatNext; projectId: string }) {
  if (next.kind === "needs_you") return "It needs you.";
  if (next.kind === "plan_finished") return "The plan is finished.";
  return (
    <>
      <Link className="lk" to={taskPath({ id: next.id, project_id: projectId })}>
        {next.key}
      </Link>
      {next.runs ? " runs now." : " starts next."}
    </>
  );
}

/** What Live says about a task that ended, above its log. It counts as seen when `pane` was on the screen. */
export function Ended({ ended, pane }: { ended: EndedTask; pane: RefObject<HTMLElement | null> }) {
  const { task } = ended.item;
  const end = endOf(ended);
  const see = useEndedStore((s) => s.see);
  useOnScreen(pane, useCallback(() => see(end), [see, end]));
  const now = useNow();
  return (
    <>
      <How task={task} />
      {!needsPerson(task) && task.summary && (
        <p className="line-clamp-3 text-fg2" title={task.summary}>
          <MarkdownLine text={task.summary} />
        </p>
      )}
      <p className="text-fg2">
        Ended {formatRelative(ended.ended_at, now)}.{" "}
        {ended.next && <Next next={ended.next} projectId={task.project_id} />}
      </p>
    </>
  );
}
