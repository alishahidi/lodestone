import { useMemo } from "react";
import type { Run, Task } from "@/bindings";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { LogStream } from "@/components/LogStream";
import { formatMoment } from "@/lib/format";
import { readable } from "@/lib/runLog";
import { isActive } from "@/lib/tasks";
import { useRunLog } from "@/queries/hooks";
import { runWord } from "./runWord";

const quiet = (text: string) => <p className="text-fg2">{text}</p>;

function Lines({ task, run }: { task: Task; run: Run }) {
  const live = run.exit_status === "running";
  const log = useRunLog(task.id, run.id, live);
  const lines = useMemo(() => readable(log.data?.lines ?? [], log.data?.dropped), [log.data]);
  if (log.isError && !log.data) return <ErrorState title="Could not read the log" error={log.error} onRetry={() => log.refetch()} />;
  if (!log.data) return <LoadingState label="Loading the log" rows={6} />;
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <p className="text-xs text-fg3">
        {runWord(run)}, started {formatMoment(run.started_at)}
        {log.data.cut && ". The beginning is left out, because it is long"}
      </p>
      {lines.length > 0
        ? <LogStream tools lines={lines} label={`Log of ${task.key}`} style={{ maxHeight: "50vh" }} />
        : quiet(live ? "Claude Code has not said anything yet." : "This run wrote nothing.")}
    </div>
  );
}

/** What Claude Code said and did in a run, as it happens. */
export function RunLog({ task, run }: { task: Task; run: Run | undefined }) {
  if (run) return <Lines key={run.id} task={task} run={run} />;
  return quiet(isActive(task) ? "The project is checked as it is, before Claude Code starts." : "Nobody has worked on this task yet.");
}
