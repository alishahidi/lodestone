import { useState } from "react";
import type { Task } from "@/bindings";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { Field, Textarea } from "@/components/Field";
import { errorMessage } from "@/lib/errors";
import { useCancelTask } from "@/queries/hooks";

/** Most characters the backend takes. */
const MAX_REASON = 4000;

function Reason({ task, onClose }: { task: Task; onClose: () => void }) {
  const [words, setWords] = useState("");
  const cancel = useCancelTask(task.id);
  return (
    <Dialog
      open
      busy={cancel.isPending}
      onOpenChange={(open) => !open && onClose()}
      title={`Cancel ${task.key}?`}
      description="Its session ends at once, also in the middle of a step. What it changed so far stays, so you can look at it, try again, or mark it as done."
      footer={
        <>
          <Button variant="quiet" disabled={cancel.isPending} onClick={onClose}>
            Keep it
          </Button>
          <Button variant="danger" disabled={cancel.isPending} onClick={() => cancel.mutate(words, { onSuccess: onClose })}>
            Cancel the task
          </Button>
        </>
      }
    >
      <Field
        label="Why?"
        hint="It is kept with the task, and the next try reads it. You can leave it empty."
        error={cancel.error ? errorMessage(cancel.error) : null}
      >
        {({ id, describedBy }) => (
          <Textarea id={id} aria-describedby={describedBy} rows={3} maxLength={MAX_REASON} value={words} onChange={(e) => setWords(e.target.value)} />
        )}
      </Field>
    </Dialog>
  );
}

/** Ends the work on a task, and asks why. */
export function CancelTask({ task }: { task: Task }) {
  const [asks, setAsks] = useState(false);
  return (
    <>
      <Button variant="quietDanger" className="ml-auto" aria-label={`Cancel ${task.key}`} onClick={() => setAsks(true)}>
        Cancel
      </Button>
      {asks && <Reason task={task} onClose={() => setAsks(false)} />}
    </>
  );
}
