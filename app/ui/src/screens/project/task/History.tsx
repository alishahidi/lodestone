import type { Run } from "@/bindings";
import { Button } from "@/components/Button";
import { StatusLabel } from "@/components/Status";
import { formatDuration, formatMoment, formatTokens } from "@/lib/format";
import { isWork, tokensOf } from "./runs";
import { ends, runWord } from "./runWord";

/** Every session of Claude Code for the task, the newest first. */
export function History({ runs, onShowLog, onShowPacket }: { runs: Run[]; onShowLog: (runId: string) => void; onShowPacket: (runId: string) => void }) {
  if (runs.length === 0) return <p className="text-fg2">Nobody has worked on this task yet.</p>;
  return (
    <ul>
      {runs.toReversed().map((run) => {
        const end = ends[run.exit_status];
        const facts = [
          formatMoment(run.started_at),
          run.ended_at && formatDuration(run.ended_at - run.started_at),
          run.model,
          `${formatTokens(tokensOf(run))} tokens`,
        ];
        return (
          <li key={run.id} className="li flex-wrap">
            <div className="flex min-w-0 flex-1 flex-col">
              <StatusLabel status={end.status}>{`${runWord(run)} ${end.word}`}</StatusLabel>
              <span className="text-xs text-fg2">{facts.filter(Boolean).join(", ")}</span>
              {run.error && <span className="text-fg2 [overflow-wrap:anywhere]">{run.error}</span>}
            </div>
            {isWork(run) && (
              <Button variant="quiet" onClick={() => onShowPacket(run.id)} aria-label={`Show the context packet of ${formatMoment(run.started_at)}`}>
                Show packet
              </Button>
            )}
            <Button variant="quiet" onClick={() => onShowLog(run.id)} aria-label={`Show the log of ${formatMoment(run.started_at)}`}>
              Show log
            </Button>
          </li>
        );
      })}
    </ul>
  );
}
