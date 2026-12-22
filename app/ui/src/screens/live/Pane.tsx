import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { Link } from "react-router";
import type { Permission, Run, Task, WorkItem } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { LogStream } from "@/components/LogStream";
import { MarkdownLine } from "@/components/Markdown";
import { Tape } from "@/components/Meters";
import { StatusLabel } from "@/components/Status";
import { formatTokens, formatUsd } from "@/lib/format";
import { readable } from "@/lib/runLog";
import { tapeOf, tapeText } from "@/lib/tape";
import { isActive, taskPath } from "@/lib/tasks";
import { useCheckpoints, useRunLog } from "@/queries/hooks";
import { useTaskRuns } from "@/stores/tasks";
import { Elapsed } from "../project/plan/Progress";
import { Asks } from "../project/task/Asks";
import { CancelTask } from "../project/task/CancelTask";
import { CheckpointsPanel } from "../project/task/Checkpoints";
import { PauseTask } from "../project/task/PauseTask";
import { Say } from "../project/task/Say";
import { tokensOf } from "../project/task/runs";
import { runWord } from "../project/task/runWord";
import { useStepText } from "./WorkRows";

const quiet = (text: string) => <p className="flex-1 border-t border-line p-3 text-fg2">{text}</p>;

/** The tape of a run and its log. Without the log when `covered`: something else stands in its place. */
function Stream({ task, run, covered }: { task: Task; run: Run; covered: boolean }) {
  const live = run.exit_status === "running";
  const log = useRunLog(task.id, run.id, live);
  const lines = useMemo(() => readable(log.data?.lines ?? []), [log.data]);
  const kept = useCheckpoints(task.id, isActive(task));
  const ticks = tapeOf(log.data ?? { lines: [], cut: false }, live, kept.data?.filter((c) => c.run_id === run.id));
  if (log.isError && !log.data && !covered) return <ErrorState title="Could not read the log" error={log.error} onRetry={() => log.refetch()} />;
  return (
    <>
      <div className="px-3 pb-3">
        <Tape ticks={ticks} label={tapeText(ticks)} />
      </div>
      {!covered && lines.length === 0 && quiet(log.data ? "Claude Code has not said anything yet." : "Loading the log.")}
      {!covered && lines.length > 0 && (
        <LogStream lines={lines} label={`Log of ${task.key}`} style={{ flex: 1, borderTop: "1px solid var(--line)" }} />
      )}
    </>
  );
}

/** One task that runs or is paused: what it is, what it used, and its log or its checkpoints. */
export function Pane({ item: { task, project, run: newest, over_estimate, unread, pausing }, asks }: { item: WorkItem; asks: Permission[] }) {
  const [shows, setShows] = useState<"log" | "checkpoints">("log");
  const checkpoints = shows === "checkpoints";
  /** The edited prompt of a retry. It stays while the user looks at the log. */
  const [prompt, setPrompt] = useState<string | null>(null);
  const pane = useRef<HTMLElement>(null);
  const toggle = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    const own = pane.current;
    // It goes away when the work on its task ends or begins anew, and must not take the keyboard with it.
    return () => {
      if (own?.contains(document.activeElement)) document.getElementById("main")?.focus();
    };
  }, []);
  const latest = useTaskRuns((s) => s.runs[task.id]);
  // How it went before the pause is over.
  const progress = task.status === "paused" ? undefined : latest;
  const overview = newest?.kind === "summarize" && newest.exit_status === "running";
  // While a try is prepared, the newest run is one of the last try, or it looks at the files for this one.
  const run = progress?.step === "preparing" && !overview ? null : newest;
  return (
    <article ref={pane} className="pane flex min-h-0 min-w-0 flex-col overflow-x-hidden overflow-y-auto" tabIndex={-1} aria-label={`${task.key} live`}>
      <div className="flex min-w-0 flex-col gap-1 p-3">
        <div className="flex min-w-0 items-center gap-2">
          <Link className="lk shrink-0 font-bold" to={taskPath(task)}>
            {task.key}
          </Link>
          <span className="truncate text-fg2">{project}</span>
          <StatusLabel status={task.status} className="ml-auto shrink-0" />
        </div>
        <span className="truncate" title={task.title}>
          <MarkdownLine text={task.title} />
        </span>
        <div className="flex min-w-0 gap-2 text-xs text-fg2">
          {run && (
            <>
              {overview && <span className="shrink-0">{runWord(run).toLowerCase()}</span>}
              <span>{run.model}</span>
              <span>{formatTokens(tokensOf(run))} tokens</span>
              {run.usage.cost_usd ? <span>{formatUsd(run.usage.cost_usd)}</span> : null}
            </>
          )}
          <span className="ml-auto truncate">{useStepText(task)}</span>
        </div>
        {over_estimate && <span className="text-xs text-blocked">Far over its estimate</span>}
        <Elapsed run={progress} className="truncate text-xs text-fg3" />
        {task.status === "paused" && task.status_reason && (
          <span className="truncate text-xs text-fg3" title={task.status_reason}>
            {task.status_reason}
          </span>
        )}
        <div className="@container -mx-2">
          <div className="flex min-w-0 items-center gap-2">
            <PauseTask task={task} pausing={pausing} />
            <Button
              ref={toggle}
              variant="quiet"
              pressed={checkpoints}
              aria-pressed={undefined}
              aria-expanded={checkpoints}
              aria-label={`Checkpoints of ${task.key}`}
              onClick={() => setShows(checkpoints ? "log" : "checkpoints")}
            >
              <Icon name="undo" />
              Checkpoints
            </Button>
            <CancelTask task={task} />
          </div>
        </div>
      </div>
      {run && <Stream key={run.id} task={task} run={run} covered={checkpoints} />}
      {checkpoints && (
        <CheckpointsPanel
          task={task}
          prompt={prompt}
          onPrompt={setPrompt}
          onDone={() => {
            setPrompt(null);
            setShows("log");
            toggle.current?.focus();
          }}
        />
      )}
      {!run && !checkpoints && quiet("The project is checked as it is, before Claude Code starts.")}
      <Asks asks={asks} />
      {/* Hidden and not gone: a message that is half written stays. */}
      <div hidden={checkpoints} className="shrink-0">
        <Say task={task} unread={unread} />
      </div>
    </article>
  );
}
