import { useMemo, useRef, useState, type ReactNode } from "react";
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
import { canGoBack, isActive, isResearch, taskPath } from "@/lib/tasks";
import { useKeepFocus } from "@/lib/useKeepFocus";
import { useCheckpoints, useGoesBack, useRunLog } from "@/queries/hooks";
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

/** A run in ticks. It reads what is new, also while something else stands in the place of the log. */
function RunTape({ task, run }: { task: Task; run: Run }) {
  const live = run.exit_status === "running";
  const log = useRunLog(task.id, run.id, live);
  const kept = useCheckpoints(task.id, isActive(task));
  const ticks = tapeOf(log.data ?? { lines: [], cut: false }, live, kept.data?.filter((c) => c.run_id === run.id));
  return <Tape ticks={ticks} label={tapeText(ticks)} />;
}

/** The log of a run. {@link RunTape} reads it again and again, so this only shows it. */
function Log({ task, run }: { task: Task; run: Run }) {
  const log = useRunLog(task.id, run.id, false);
  const lines = useMemo(() => readable(log.data?.lines ?? [], log.data?.dropped), [log.data]);
  if (log.isError && !log.data) return <ErrorState title="Could not read the log" error={log.error} onRetry={() => log.refetch()} />;
  if (lines.length === 0) return quiet(log.data ? "Claude Code has not said anything yet." : "Loading the log.");
  return <LogStream lines={lines} label={`Log of ${task.key}`} style={{ flex: 1, borderTop: "1px solid var(--line)" }} />;
}

interface PaneProps {
  item: WorkItem;
  asks: Permission[];
  /** What to say, and what can be done, while nobody works on the task. Without it somebody does, or it is paused. */
  rest?: ReactNode;
}

/** One task: what it is, what it used, and its log or its checkpoints. While somebody works on it, it can be steered here. */
export function Pane({ item: { task, project, run: newest, over_estimate, unread, pausing, cancelling }, asks, rest }: PaneProps) {
  const [shows, setShows] = useState<"log" | "checkpoints">("log");
  const checkpoints = shows === "checkpoints";
  const ends = useGoesBack(task.id) || cancelling;
  const pane = useKeepFocus<HTMLElement>();
  const toggle = useRef<HTMLButtonElement>(null);
  const step = useStepText(task);
  const latest = useTaskRuns((s) => s.runs[task.id]);
  // How it went before the pause is over.
  const progress = rest || task.status === "paused" ? undefined : latest;
  const overview = newest?.kind === "summarize" && newest.exit_status === "running";
  // While a try is prepared, the newest run is one of the last try, or it looks at the files for this one.
  const run = progress?.step === "preparing" && !overview ? null : newest;
  return (
    <article ref={pane} className="pane flex min-h-0 min-w-0 flex-col overflow-x-hidden overflow-y-auto" tabIndex={-1} aria-label={`${task.key} live`}>
      <div className="flex min-w-0 flex-col gap-1 px-3 pt-3 pb-1">
        <div className="flex min-w-0 items-center gap-2">
          <Link className="lk shrink-0 py-0.5 font-bold" to={taskPath(task)}>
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
          <span className="ml-auto truncate">{!rest && step}</span>
        </div>
        {over_estimate && <span className="text-xs text-blocked">Far over its estimate</span>}
        <Elapsed run={progress} className="truncate text-xs text-fg3" />
        {task.status === "paused" && task.status_reason && (
          <span className="truncate text-xs text-fg3" title={task.status_reason}>
            {task.status_reason}
          </span>
        )}
        {run && <RunTape key={run.id} task={task} run={run} />}
        <div className="@container -mx-2" hidden={!canGoBack(task) && Boolean(rest)}>
          <div className="flex min-w-0 items-center gap-2 @max-[300px]:gap-0">
            {!rest && <PauseTask task={task} pausing={pausing} ends={ends} />}
            {!isResearch(task) && <Button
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
            </Button>}
            {!rest && <CancelTask task={task} cancelling={cancelling} ends={ends} />}
          </div>
        </div>
      </div>
      {rest && !checkpoints && <div className="flex min-w-0 shrink-0 flex-col gap-2 border-t border-line p-3 [overflow-wrap:anywhere]">{rest}</div>}
      {run && !checkpoints && <Log key={run.id} task={task} run={run} />}
      {checkpoints && (
        <CheckpointsPanel
          task={task}
          onDone={() => {
            setShows("log");
            toggle.current?.focus();
          }}
        />
      )}
      {!run && !rest && !checkpoints && quiet(isResearch(task) ? "Claude Code starts soon." : "The project is checked as it is, before Claude Code starts.")}
      <Asks asks={asks} />
      {/* Hidden and not gone: a message that is half written stays. */}
      {!rest && (
        <div hidden={checkpoints} className="shrink-0">
          <Say task={task} unread={unread} cancelling={cancelling} />
        </div>
      )}
    </article>
  );
}
