import { useEffect, useRef } from "react";
import type { Checkpoint, Task } from "@/bindings";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { labelOf } from "@/lib/checkpoints";
import { formatMoment } from "@/lib/format";
import { isActive } from "@/lib/tasks";
import { useCheckpoints } from "@/queries/hooks";

const Failed = ({ error, onRetry }: { error: unknown; onRetry: () => void }) => (
  <ErrorState title="Could not read the checkpoints" error={error} onRetry={onRetry} />
);

/** What a checkpoint is called, with the paths of all its files behind the mouse. */
function Label({ checkpoint }: { checkpoint: Checkpoint }) {
  return (
    <span className="min-w-0 flex-1 truncate" title={checkpoint.files.join("\n") || undefined}>
      {labelOf(checkpoint)}
    </span>
  );
}

const Time = ({ checkpoint }: { checkpoint: Checkpoint }) => <span className="shrink-0 text-xs text-fg3">{formatMoment(checkpoint.created_at)}</span>;

/** The checkpoints of a task in its pane on Live, where its log was. The newest is at the end, and in view. */
export function CheckpointsPanel({ task }: { task: Task }) {
  const kept = useCheckpoints(task.id, isActive(task));
  const box = useRef<HTMLDivElement>(null);
  const loaded = kept.data !== undefined;
  useEffect(() => {
    if (loaded && box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [loaded]);
  return (
    <div ref={box} className="scroll min-h-30 flex-1 border-t border-line px-3 pb-3" role="region" tabIndex={0} aria-label={`Checkpoints of ${task.key}`}>
      {kept.isError && !kept.data && <Failed error={kept.error} onRetry={() => kept.refetch()} />}
      {kept.isPending && <LoadingState label="Loading the checkpoints" />}
      {kept.data?.length === 0 && (
        <p className="py-3 text-fg2">No checkpoint yet. One is kept when a session begins, and after each step that changes files.</p>
      )}
      <ul>
        {kept.data?.map((c) => (
          <li key={c.id} className="li">
            <Label checkpoint={c} />
            <Time checkpoint={c} />
          </li>
        ))}
      </ul>
    </div>
  );
}

/** The checkpoints of a task in its history. Nothing for a task without any, such as one that is done. */
export function CheckpointsInHistory({ task }: { task: Task }) {
  const kept = useCheckpoints(task.id, isActive(task));
  if (kept.isError && !kept.data) return <Failed error={kept.error} onRetry={() => kept.refetch()} />;
  if (!kept.data?.length) return null;
  const attempts = new Set(kept.data.map((c) => c.attempt)).size;
  return (
    <section className="flex min-w-0 flex-col gap-2 pt-4">
      <h3 className="text-fg2">{attempts === 1 ? "Checkpoints in this attempt" : "Checkpoints"}</h3>
      <ul>
        {kept.data.map((c) => (
          <li key={c.id} className="li">
            <span className="w-26 shrink-0 text-fg3">{formatMoment(c.created_at)}</span>
            <Label checkpoint={c} />
          </li>
        ))}
      </ul>
    </section>
  );
}
