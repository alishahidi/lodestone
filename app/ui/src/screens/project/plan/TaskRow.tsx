import { useRef } from "react";
import type { Task } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState } from "@/components/Feedback";
import { MarkdownLine } from "@/components/Markdown";
import { StatusLabel } from "@/components/Status";
import { isAppError } from "@/lib/errors";
import { useStopTask, useTaskRunState } from "@/queries/hooks";
import { useTaskRuns, type TaskRun } from "@/stores/tasks";
import { Elapsed, useFocusAfterRun } from "./Progress";

const doing: Record<TaskRun["step"], string> = {
  preparing: "Preparing a folder and checking the project as it is",
  working: "Claude Code is working",
  checking: "Checking the work",
};

/** How the work goes, and the way to stop it. Mounted only while it goes on, so "Stopping" is forgotten after it. */
function Working({ task }: { task: Task }) {
  const run = useTaskRuns((s) => s.runs[task.id]);
  const stop = useStopTask(task.project_id);
  const stopping = stop.isPending || stop.isSuccess;
  const attempt = run && run.attempt > 1 ? `, attempt ${run.attempt}` : "";
  return (
    <div className="flex min-w-0 items-center gap-2">
      <div className="flex min-w-0 flex-1 flex-col" role="status">
        <StatusLabel status={run?.step === "checking" ? "verifying" : "in_progress"} className="whitespace-normal">
          {doing[run?.step ?? "working"] + attempt}
        </StatusLabel>
        <span aria-live="off">
          <Elapsed run={run} />
        </span>
      </div>
      <Button disabled={stopping} onClick={() => stop.mutate()}>
        {stopping ? "Stopping" : "Stop"}
      </Button>
    </div>
  );
}

/** What came of the work: why it needs a person, or its commit. */
function Outcome({ task }: { task: Task }) {
  const run = useTaskRunState(task.project_id);
  if (run?.status === "error" && run.taskId === task.id) {
    if (isAppError(run.error) && run.error.code === "cancelled") return null;
    return <ErrorState title="Could not work on this task" error={run.error} />;
  }
  if (task.commit_sha) return <p className="text-fg2">Commit {task.commit_sha.slice(0, 7)}</p>;
  if (task.status !== "needs_human" && task.status !== "failed") return null;
  return <p className="whitespace-pre-wrap text-fg2">{task.status_reason}</p>;
}

/** A task of the approved plan. `onRun` is missing while it cannot start. */
export function TaskRow({ task, running, onRun }: { task: Task; running: boolean; onRun?: () => void }) {
  const row = useRef<HTMLLIElement>(null);
  useFocusAfterRun(running, row);
  const again = task.status === "needs_human" || task.status === "failed";
  return (
    <li ref={row} tabIndex={-1} className="li flex-col items-stretch!">
      <div className="flex min-w-0 items-center gap-2">
        <b className="min-w-16 shrink-0">{task.key}</b>
        <span className="min-w-0 flex-1 [overflow-wrap:anywhere]">
          <MarkdownLine text={task.title} />
        </span>
        {!running && <StatusLabel status={task.status} />}
        {!running && onRun && (
          <Button onClick={onRun} aria-label={`${again ? "Try again" : "Run"} ${task.key}`}>
            {again ? "Try again" : "Run"}
          </Button>
        )}
      </div>
      {running ? <Working task={task} /> : <Outcome task={task} />}
    </li>
  );
}
