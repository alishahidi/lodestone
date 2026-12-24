import { useRef, useState, type ReactNode } from "react";
import { Link } from "react-router";
import type { EndedTask, Permission, Run, Task, WorkItem } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { LogStream, type LogLine } from "@/components/LogStream";
import { MarkdownLine } from "@/components/Markdown";
import { Tape } from "@/components/Meters";
import { StatusLabel } from "@/components/Status";
import { formatClock, formatTokens, formatUsd } from "@/lib/format";
import { tapeOf, tapeText } from "@/lib/tape";
import { canGoBack, isActive, isResearch, needsPerson, taskPath } from "@/lib/tasks";
import { useLate } from "@/lib/useLate";
import { useHoldFocus } from "@/lib/useHoldFocus";
import { useKeepFocus } from "@/lib/useKeepFocus";
import { useCheckpoints, useGoesBack, useRunLog, useRunLogs } from "@/queries/hooks";
import { useDrafts } from "@/stores/drafts";
import { useTaskRuns } from "@/stores/tasks";
import { Elapsed } from "../project/plan/Progress";
import { Asks } from "../project/task/Asks";
import { CancelTask } from "../project/task/CancelTask";
import { CheckpointsPanel } from "../project/task/Checkpoints";
import { PauseTask } from "../project/task/PauseTask";
import { Say } from "../project/task/Say";
import { tokensOf } from "../project/task/runs";
import { runWord } from "../project/task/runWord";
import { Ended } from "./Ended";
import { useStepText } from "./WorkRows";

const quiet = (text: ReactNode) => <p className="flex-1 border-t border-line p-3 text-fg2">{text}</p>;

/** Only when it takes a while: a log is there at once most of the time. */
const LoadingLog = () => useLate() && "Loading the log.";

/** A run in ticks. It reads what is new, also while something else stands in the place of the log. */
function RunTape({ task, run }: { task: Task; run: Run }) {
  const live = run.exit_status === "running";
  const log = useRunLog(task.id, run.id, live);
  const kept = useCheckpoints(task.id, isActive(task));
  const ticks = tapeOf(log.data ?? { lines: [], cut: false }, live, kept.data?.filter((c) => c.run_id === run.id));
  return <Tape ticks={ticks} label={tapeText(ticks)} />;
}

/**
 * The log of a run and below it those of its reviews, so that a reader keeps the place when a review begins and when the
 * task ends. {@link RunTape} reads the newest again and again, so this only shows them.
 */
function Log({ task, runs }: { task: Task; runs: Run[] }) {
  const logs = useRunLogs(task.id, runs.map((r) => r.id));
  const [log] = logs;
  const lines = (log?.data ?? []).concat(runs.slice(1).flatMap((run, i) => {
    const start: LogLine = { id: run.id, time: formatClock(run.started_at).slice(0, 5), kind: "review", text: "The work is reviewed now." };
    return [start, ...(logs[i + 1]?.data ?? []).map((line) => ({ ...line, id: `${run.id} ${line.id}` }))];
  }));
  if (log?.isError && !log.data) return <ErrorState title="Could not read the log" error={log.error} onRetry={() => void log.refetch()} />;
  if (lines.length === 0) return quiet(log?.data ? "Claude Code has not said anything yet." : <LoadingLog />);
  return <LogStream lines={lines} label={`Log of ${task.key}`} style={{ flex: 1, borderTop: "1px solid var(--line)" }} />;
}

interface PaneProps {
  item: WorkItem;
  asks: Permission[];
  /** What to say, and what can be done, while nobody works on the task. Without it somebody does, or it is paused. */
  rest?: ReactNode;
  /** How it ended, for a task whose work ended. That stands in the place of `rest`. */
  ended?: EndedTask;
  onClose?: () => void;
}

/** Why a message that is half written cannot be sent any more, and what becomes of it. */
const overText = (task: Task) =>
  needsPerson(task) ? 'Its session ended. What you wrote is in "Say something and try again" too.' : "Its session ended, so nobody reads messages any more.";

/** One task: what it is, what it used, and its log or its checkpoints. While somebody works on it, it can be steered here. */
export function Pane({ item: { task, project, run: newest, reviews, over_estimate, unread, pausing, cancelling }, asks, rest: atRest, ended, onClose }: PaneProps) {
  const [shows, setShows] = useState<"log" | "checkpoints">("log");
  const ends = useGoesBack(task.id) || cancelling;
  const pane = useKeepFocus<HTMLElement>();
  const rest = ended ? <Ended ended={ended} pane={pane} /> : atRest;
  const checkpoints = shows === "checkpoints" && (!rest || canGoBack(task));
  const focus = useHoldFocus(pane, Boolean(rest));
  const isHalfWritten = useDrafts((s) => Boolean(s.drafts[task.id]?.message?.trim()));
  const toggle = useRef<HTMLButtonElement>(null);
  const step = useStepText(task);
  const latest = useTaskRuns((s) => s.runs[task.id]);
  // How it went before the pause is over.
  const progress = rest || task.status === "paused" ? undefined : latest;
  const overview = newest?.kind === "summarize" && newest.exit_status === "running";
  // While a try is prepared, the newest run is one of the last try, or it looks at the files for this one.
  const run = progress?.step === "preparing" && !overview ? null : newest;
  // While it is reviewed, the review is what goes on.
  const now = (!rest && reviews.at(-1)) || run;
  return (
    <article ref={pane} data-tall={checkpoints || asks.length > 0 || undefined} className="pane appear flex min-h-0 min-w-0 flex-col overflow-x-hidden overflow-y-auto" tabIndex={-1} aria-label={`${task.key} live`} {...focus}>
      <div className="flex min-w-0 flex-col gap-1 px-3 pt-3 pb-1">
        <div className="flex min-w-0 items-center gap-2">
          <Link className="lk shrink-0 py-0.5 font-bold" to={taskPath(task)}>
            {task.key}
          </Link>
          <span dir="auto" className="truncate text-fg2">{project}</span>
          <StatusLabel status={task.status} className="ml-auto shrink-0" />
          {onClose && (
            <Button
              variant="quiet"
              iconOnly
              aria-label={`Close ${task.key}`}
              title="Close"
              onClick={() => {
                // The keyboard goes on in the next pane.
                const next = pane.current?.nextElementSibling ?? pane.current?.previousElementSibling;
                if (next instanceof HTMLElement) next.focus();
                onClose();
              }}
            >
              <Icon name="x" />
            </Button>
          )}
        </div>
        <span dir="auto" className="truncate" title={task.title}>
          <MarkdownLine text={task.title} />
        </span>
        <div className="flex min-w-0 gap-2 text-xs text-fg2">
          {run && now && (
            <>
              {overview && <span className="shrink-0">{runWord(run).toLowerCase()}</span>}
              <span>{now.model}</span>
              <span>{formatTokens(tokensOf(now))} tokens</span>
              {now.usage.cost_usd ? <span>{formatUsd(now.usage.cost_usd)}</span> : null}
            </>
          )}
          <span dir="auto" className="ml-auto truncate">{!rest && step}</span>
        </div>
        {over_estimate && <span className="text-xs text-blocked">Far over its estimate</span>}
        <Elapsed run={progress} className="truncate text-xs text-fg3" />
        {task.status === "paused" && task.status_reason && (
          <span dir="auto" className="truncate text-xs text-fg3" title={task.status_reason}>
            {task.status_reason}
          </span>
        )}
        {run && now && <RunTape key={now.id} task={task} run={now} />}
        <div className="@container pt-1" hidden={!canGoBack(task) && Boolean(rest)}>
          <div className="flex min-w-0 flex-wrap items-center gap-2 @max-[284px]:gap-1">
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
      {run && !checkpoints && <Log key={run.id} task={task} runs={[run, ...reviews]} />}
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
      {(!rest || isHalfWritten) && (
        <div hidden={checkpoints} className="shrink-0">
          <Say task={task} unread={unread} cancelling={cancelling} over={rest ? overText(task) : undefined} />
        </div>
      )}
    </article>
  );
}
