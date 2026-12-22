import { useId } from "react";
import type { Task } from "@/bindings";
import { Button } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { usePauseTask, useResumeTask } from "@/queries/hooks";

/** Pauses one task after its step, or goes on with it. One button for all, so the keyboard stays on it. */
export function PauseTask({ task, pausing }: { task: Task; pausing: boolean }) {
  const pause = usePauseTask(task);
  const resume = useResumeTask(task);
  const note = useId();
  const paused = task.status === "paused";
  const waits = !paused && (pausing || pause.isPending);
  const checking = task.status === "verifying";
  const why = waits ? "It finishes its step first" : checking ? "The work is checked now, and no session runs" : undefined;
  const word = paused ? "Resume" : waits ? "Pausing" : "Pause";
  const busy = Boolean(why) || resume.isPending;
  return (
    <>
      <Button
        variant="quiet"
        // Not `disabled`: that would lose the focus.
        aria-disabled={busy}
        aria-label={`${word} ${task.key}`}
        aria-describedby={why && note}
        title={why ?? word}
        onClick={() => busy || (paused ? resume : pause).mutate(undefined)}
      >
        <Icon name={paused ? "play" : "pause"} />
        {/* A narrow pane on Live has no room for the word. */}
        <span className="@max-[300px]:hidden">{word}</span>
      </Button>
      {why && (
        <span id={note} className="sr-only">
          {why}
        </span>
      )}
    </>
  );
}
