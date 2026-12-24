import { useId, type ReactNode } from "react";
import type { Checkpoint, GoBack as How, Task } from "@/bindings";
import { Button } from "@/components/Button";
import { Field } from "@/components/Field";
import { SendKey, WriteBox } from "@/components/WriteBox";
import { filesAt } from "@/lib/checkpoints";
import { errorMessage } from "@/lib/errors";
import { useGoBack, useGoesBack } from "@/queries/hooks";
import { useDrafts } from "@/stores/drafts";

/** Most characters the backend takes. */
const MAX_PROMPT = 4000;

/** What ends at once when the task goes back now. Nothing for one that nobody works on. */
function endsOf({ status }: Task): string | null {
  if (status === "in_progress") return "Its session ends at once, not after its step.";
  return status === "verifying" ? "The check of its work ends at once." : null;
}

const Note = ({ id, children }: { id: string; children: ReactNode }) => (
  <p id={id} className="text-xs text-fg3">
    {children}
  </p>
);

/**
 * What the user can do with a checkpoint: only the files go back, or the work goes on from there.
 */
export function GoBack({ task, checkpoint, onDone }: { task: Task; checkpoint: Checkpoint; onDone: () => void }) {
  const prompt = useDrafts((s) => s.drafts[task.id]?.prompt);
  const write = useDrafts((s) => s.write);
  const { goBack, error, failedAt } = useGoBack(task);
  const busy = useGoesBack(task.id);
  const id = useId();
  const words = prompt ?? (task.description || task.title);
  const ends = endsOf(task);
  // At its start a session has said nothing yet that a copy could remember.
  const remembers = checkpoint.kind !== "start" && checkpoint.message;

  const action = (how: How, cannot = false) => ({
    // Not `disabled`: that would lose the focus.
    "aria-disabled": busy || cannot,
    "aria-describedby": ends ? `${id}-${how} ${id}-ends` : `${id}-${how}`,
    onClick: () => cannot || goBack({ checkpointId: checkpoint.id, how, prompt: how === "retry" ? words : undefined }, onDone),
  });

  return (
    <div className="flex min-w-0 flex-col gap-2">
      <p className="text-xs text-fg2 [overflow-wrap:anywhere]">
        {filesAt(checkpoint)} What is there now is kept as a checkpoint too.
      </p>
      {ends && (
        <p id={`${id}-ends`} className="text-xs text-human">
          {ends}
        </p>
      )}
      <div className="flex min-w-0 flex-col gap-1">
        <Button {...action("files")}>Go back to here</Button>
        <Note id={`${id}-files`}>Pauses it. Its session still knows everything.</Note>
      </div>
      <details className="min-w-0">
        <summary className="lk w-fit py-0.5">More</summary>
        <div className="flex min-w-0 flex-col gap-2 pt-2">
      <div className="flex min-w-0 flex-col gap-1">
        <Button {...action("fork")}>Fork a new attempt from here</Button>
        <Note id={`${id}-fork`}>
          {remembers ? "Starts at once. Does not know what came later." : "Starts at once, with a new session."}
        </Note>
      </div>
      <div className="flex min-w-0 flex-col gap-1 pt-1">
        <Field label="Or try again from here with an edited prompt">
          {(ids) => (
            <WriteBox id={ids.id} rows={2} limit={MAX_PROMPT} value={words} readOnly={busy} onChange={(text) => write(task.id, { prompt: text })} onSend={action("retry", words.trim() === "" || busy).onClick} />
          )}
        </Field>
        <Button {...action("retry", words.trim() === "")}>Retry with this prompt</Button>
        <Note id={`${id}-retry`}>Starts a new session, with this as the task.</Note>
        <SendKey />
      </div>
        </div>
      </details>
      {failedAt === checkpoint.id && !busy && (
        <p role="alert" className="text-xs text-failed [overflow-wrap:anywhere]">
          {errorMessage(error)}
        </p>
      )}
    </div>
  );
}
