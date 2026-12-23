import { useEffect, useId, useRef, useState } from "react";
import type { Checkpoint, Task } from "@/bindings";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { labelOf, partsOf } from "@/lib/checkpoints";
import { formatExact } from "@/lib/format";
import { canGoBack, isActive } from "@/lib/tasks";
import { useCheckpoints, useGoesBack } from "@/queries/hooks";
import { GoBack } from "./GoBack";

const Failed = ({ error, onRetry }: { error: unknown; onRetry: () => void }) => (
  <ErrorState title="Could not read the checkpoints" error={error} onRetry={onRetry} />
);

/** What a checkpoint is called, with the paths of all its files behind the mouse. */
function Label({ checkpoint }: { checkpoint: Checkpoint }) {
  const label = labelOf(checkpoint);
  const [start, end] = partsOf(label);
  return (
    <span className="flex min-w-0 flex-1" title={checkpoint.files.join("\n") || undefined}>
      {end ? (
        <>
          <span className="sr-only">{label}</span>
          <span aria-hidden className="truncate">{start}</span>
          <span aria-hidden className="shrink-0 whitespace-pre">{end}</span>
        </>
      ) : (
        start
      )}
    </span>
  );
}

/** One of them can be chosen. The newest is at the end, and in view. */
function Choice({ task, kept, chosen, onChoose }: { task: Task; kept: Checkpoint[]; chosen: Checkpoint; onChoose: (id: string) => void }) {
  const name = useId();
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (box.current) box.current.scrollTop = box.current.scrollHeight;
  }, []);
  return (
    <div ref={box} className="scroll min-h-30 flex-1 px-3" role="radiogroup" aria-label={`Checkpoints of ${task.key}`}>
      {kept.map((c) => (
        <label key={c.id} className="ck min-h-10 border-b border-line">
          <input type="radio" name={name} checked={c.id === chosen.id} onChange={() => onChoose(c.id)} />
          <Label checkpoint={c} />
          <span className="shrink-0 text-xs text-fg3">{formatExact(c.created_at)}</span>
        </label>
      ))}
    </div>
  );
}

/** The checkpoints of a task in its pane on Live, where its log was, and the ways to go back to one. `onDone` when it went back. */
export function CheckpointsPanel({ task, onDone }: { task: Task; onDone: () => void }) {
  const kept = useCheckpoints(task.id, isActive(task));
  const [id, choose] = useState<string | null>(null);
  const newest = kept.data?.at(-1);
  const chosen = kept.data?.find((c) => c.id === id) ?? newest;
  // The newest of now stays chosen when the session goes on: what a button does must not change under the mouse.
  if (chosen && chosen.id !== id) choose(chosen.id);
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col border-t border-line">
      {kept.isError && !kept.data && <div className="px-3"><Failed error={kept.error} onRetry={() => kept.refetch()} /></div>}
      {kept.isPending && <div className="px-3"><LoadingState label="Loading the checkpoints" /></div>}
      {kept.data && chosen && (
        <>
          <Choice task={task} kept={kept.data} chosen={chosen} onChoose={choose} />
          <div className="shrink-0 border-t border-line p-3">
            <GoBack task={task} checkpoint={chosen} onDone={onDone} />
          </div>
        </>
      )}
      {kept.data && !chosen && (
        <p className="p-3 text-fg2">No checkpoint yet. One is kept when a session begins, and after each step that changes files.</p>
      )}
    </div>
  );
}

function GoBackDialog({ task, checkpoint, onClose }: { task: Task; checkpoint: Checkpoint; onClose: () => void }) {
  const busy = useGoesBack(task.id);
  return (
    <Dialog
      open
      careful
      busy={busy}
      onOpenChange={(open) => !open && onClose()}
      title={`Go back in ${task.key}`}
      description={`To the checkpoint "${labelOf(checkpoint)}".`}
      footer={
        <Button variant="quiet" aria-disabled={busy} onClick={() => busy || onClose()}>
          Keep it as it is
        </Button>
      }
    >
      <GoBack task={task} checkpoint={checkpoint} onDone={onClose} />
    </Dialog>
  );
}

/** The checkpoints of a task in its history. Nothing for a task without any, such as one that is done. */
export function CheckpointsInHistory({ task }: { task: Task }) {
  const kept = useCheckpoints(task.id, isActive(task));
  const [to, setTo] = useState<Checkpoint | null>(null);
  if (kept.isError && !kept.data) return <Failed error={kept.error} onRetry={() => kept.refetch()} />;
  if (!kept.data?.length) return null;
  const attempts = new Set(kept.data.map((c) => c.attempt)).size;
  return (
    <section className="flex min-w-0 flex-col gap-2 pt-4">
      <h3 className="text-fg2">{attempts === 1 ? "Checkpoints in this attempt" : "Checkpoints"}</h3>
      <ul>
        {kept.data.map((c) => (
          <li key={c.id} className="li">
            <span className="w-30 shrink-0 text-fg3">{formatExact(c.created_at)}</span>
            <Label checkpoint={c} />
            {canGoBack(task) && (
              <Button variant="quiet" aria-label={`Roll back to here: ${labelOf(c)}, ${formatExact(c.created_at)}`} onClick={() => setTo(c)}>
                Roll back to here
              </Button>
            )}
          </li>
        ))}
      </ul>
      {to && <GoBackDialog task={task} checkpoint={to} onClose={() => setTo(null)} />}
    </section>
  );
}
