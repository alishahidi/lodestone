import type { Packet, PartKind, Run, Task } from "@/bindings";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { formatTokens, formatWhen } from "@/lib/format";
import { isActive } from "@/lib/tasks";
import { useRunPacket } from "@/queries/hooks";

/** The name of each part, and its colour in the bar. The colour only repeats what the list says. */
const parts: Record<PartKind, { name: string; colour: string }> = {
  rules: { name: "Rules", colour: "var(--c2)" },
  architecture: { name: "Architecture", colour: "var(--c2)" },
  task: { name: "Task and acceptance criteria", colour: "var(--c3)" },
  dependencies: { name: "What the tasks before it did", colour: "var(--fg3)" },
  map: { name: "Files to start from", colour: "var(--c1)" },
  problems: { name: "What was wrong before", colour: "var(--fg3)" },
  instructions: { name: "Lodestone's instructions", colour: "var(--fg3)" },
};

function Parts({ packet }: { packet: Packet }) {
  const total = packet.parts.reduce((sum, part) => sum + part.tokens, 0);
  return (
    <>
      <p>
        Exactly what Lodestone sent to Claude Code: <b>about {formatTokens(total)} tokens</b>
      </p>
      <div className="flex h-2 min-w-0 gap-0.5" role="img" aria-label="Share of each part, in the order of the list">
        {packet.parts.map((part) => (
          <i key={part.kind} className="min-w-0.5" style={{ flex: part.tokens, background: parts[part.kind].colour }} />
        ))}
      </div>
      <ul>
        {packet.parts.map((part) => (
          <li key={part.kind} className="li">
            <i aria-hidden className="size-2.5 shrink-0 rounded-xs" style={{ background: parts[part.kind].colour }} />
            <div className="min-w-0 flex-1">
              <div className="[overflow-wrap:anywhere]">{parts[part.kind].name}</div>
              <div className="text-xs text-fg3 [overflow-wrap:anywhere]">{part.note}</div>
            </div>
            <span>{formatTokens(part.tokens)}</span>
          </li>
        ))}
      </ul>
      <pre className="code max-h-[50vh] overflow-auto" tabIndex={0} aria-label="The whole text">
        {packet.prompt}
      </pre>
      <p className="text-xs text-fg3">
        The sizes are estimates. Claude Code adds its own instructions, its tools and the project&apos;s CLAUDE.md.
      </p>
    </>
  );
}

function OfRun({ task, run }: { task: Task; run: Run }) {
  const packet = useRunPacket(task.id, run.id);
  if (packet.isError && !packet.data) {
    return <ErrorState title="Could not read the context packet" error={packet.error} onRetry={() => packet.refetch()} />;
  }
  if (packet.data === undefined) return <LoadingState label="Loading the context packet" rows={6} />;
  return (
    <div className="flex min-w-0 flex-col gap-3">
      <p className="text-xs text-fg3">For the work that started {formatWhen(run.started_at)}</p>
      {packet.data ? <Parts packet={packet.data} /> : <p className="text-fg2">What this run was told was not kept.</p>}
    </div>
  );
}

/** What Claude Code was told for a task: the parts with their sizes, and the text itself. */
export function PacketView({ task, run }: { task: Task; run: Run | undefined }) {
  if (run) return <OfRun key={run.id} task={task} run={run} />;
  return (
    <p className="text-fg2">
      {isActive(task) ? "It is put together now, before Claude Code starts." : "It is put together when the work on this task starts."}
    </p>
  );
}
