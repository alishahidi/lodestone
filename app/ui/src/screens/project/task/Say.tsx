import { useId, useRef } from "react";
import type { Task, TaskMessage } from "@/bindings";
import { Button } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { WriteBox } from "@/components/WriteBox";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { isResearch } from "@/lib/tasks";
import { useSayToTask } from "@/queries/hooks";
import { useDrafts } from "@/stores/drafts";

/** Most characters the backend takes. */
const MAX_MESSAGE = 4000;

/** Says something to the session of a task, also while it is paused, and shows what it has not read yet. `over` says why nobody reads any more. */
export function Say({ task, unread, cancelling, over, className }: { task: Task; unread: TaskMessage[]; cancelling: boolean; over?: string; className?: string }) {
  const words = useDrafts((s) => s.drafts[task.id]?.message ?? "");
  const write = useDrafts((s) => s.write);
  const note = useId();
  const box = useRef<HTMLTextAreaElement>(null);
  const say = useSayToTask(task.id);
  const nobody = over ?? (cancelling
    ? "Its session ends now, so nobody reads messages."
    : task.status === "verifying"
      ? "The work is checked now, so nobody reads messages."
      : null);
  const until = task.status === "paused" ? "Waits until it goes on: " : isResearch(task) ? "Read when it has a result, and it looks again: " : "Waits for the end of its step: ";
  const cannot = nobody !== null || say.isPending;

  function send() {
    // Also after a click on the button: the next message is written in the same place.
    box.current?.focus();
    if (cannot || !words.trim()) return;
    say.mutate(words);
  }

  return (
    <div className={cn("flex min-w-0 shrink-0 flex-col gap-2 border-t border-line p-2", className)}>
      {unread.length > 0 && (
        <ul className="scroll max-h-24 text-xs" tabIndex={0} aria-label="Messages that wait">
          {unread.map((m) => (
            <li key={m.id} className="whitespace-pre-wrap text-fg2 [overflow-wrap:anywhere]">
              <span className="text-fg3">{until}</span>
              {m.text}
            </li>
          ))}
        </ul>
      )}
      <form className="flex min-w-0 items-end gap-2" onSubmit={(e) => (e.preventDefault(), send())}>
        <WriteBox
          inputRef={box}
          rows={1}
          value={words}
          limit={MAX_MESSAGE}
          enterSends
          onSend={send}
          // Not `disabled`: that would lose the focus and hide what was written.
          readOnly={cannot}
          onChange={(message) => write(task.id, { message })}
          aria-label={`Message to ${task.key}`}
          aria-describedby={nobody || say.error ? note : undefined}
          placeholder="Add a message to this run"
        />
        <Button iconOnly type="submit" aria-label={`Send to ${task.key}`} title="Enter or Ctrl+Enter. Shift+Enter begins a new line." aria-disabled={cannot || !words.trim()}>
          <Icon name="send" />
        </Button>
      </form>
      {nobody && (
        <p id={note} className="text-xs text-fg3">
          {nobody}
        </p>
      )}
      {!nobody && say.error && (
        <p id={note} role="alert" className="text-xs text-failed">
          {errorMessage(say.error)}
        </p>
      )}
    </div>
  );
}
