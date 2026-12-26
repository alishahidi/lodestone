import { useRef } from "react";
import { Link } from "react-router";
import type { Task } from "@/bindings";
import { Button } from "@/components/Button";
import { MarkdownLine } from "@/components/Markdown";
import { StatusLabel } from "@/components/Status";
import { inFolder, isActive, isResearch, needsPerson, taskPath } from "@/lib/tasks";
import { useRetryTask } from "@/queries/hooks";
import { useTaskRuns, type TaskRun } from "@/stores/tasks";
import { useTaskMenu } from "../task/taskMenu";
import { Elapsed, useFocusAfterRun } from "./Progress";

const doing: Record<TaskRun["step"], string> = {
  preparing: "Preparing a folder and checking the project as it is",
  working: "Claude Code is working",
  checking: "Checking the work",
};

/** The same for a research task, for which nothing of the project runs. */
const looking: Record<TaskRun["step"], string> = {
  preparing: "Preparing a folder",
  working: "Claude Code is looking into it",
  checking: "Reviewing the result",
};

/** How the work goes. */
function Working({ task }: { task: Task }) {
  const run = useTaskRuns((s) => s.runs[task.id]);
  const attempt = run && run.attempt > 1 ? `, attempt ${run.attempt}` : "";
  return (
    <div className="flex min-w-0 flex-col" role="status">
      <StatusLabel status={run?.step === "checking" ? "verifying" : "in_progress"} className="whitespace-normal">
        {(isResearch(task) ? looking : doing)[run?.step ?? "working"] + attempt}
      </StatusLabel>
      <span aria-live="off">
        <Elapsed run={run} />
      </span>
    </div>
  );
}

/** What came of the work: its commit, or why it needs a person. */
function Outcome({ task }: { task: Task }) {
  if (task.status === "done" && task.commit_sha) {
    return <p className="text-fg2">Done, {inFolder}</p>;
  }
  if (!needsPerson(task) || !task.status_reason) return null;
  return <p className="whitespace-pre-wrap text-fg2 [overflow-wrap:anywhere]">{task.status_reason}</p>;
}

/** A task of the approved plan. */
export function TaskRow({ task }: { task: Task }) {
  const row = useRef<HTMLLIElement>(null);
  const retry = useRetryTask(task.project_id);
  const stuck = needsPerson(task);
  useFocusAfterRun(stuck, row);
  const working = isActive(task);
  const menu = useTaskMenu();
  return (
    <li {...menu(task)} ref={row} tabIndex={-1} className="li flex-col items-stretch!">
      <div className="flex min-w-0 items-center gap-2">
        <Link className="lk min-w-16 shrink-0 font-bold" to={taskPath(task)}>
          {task.key}
        </Link>
        <span className="min-w-0 flex-1 [overflow-wrap:anywhere]">
          <MarkdownLine text={task.title} />
        </span>
        {!working && <StatusLabel status={task.status} />}
        {stuck && (
          <Button busy={retry.isPending} onClick={() => retry.mutate({ taskId: task.id })} aria-label={`Try again ${task.key}`}>
            Try again
          </Button>
        )}
      </div>
      {working ? <Working task={task} /> : <Outcome task={task} />}
    </li>
  );
}
