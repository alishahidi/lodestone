import type { Circles, Task } from "@/bindings";
import { Button } from "@/components/Button";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { useGoBack, useGoesBack } from "@/queries/hooks";

/** Puts the files of a task back to before its session began to go in circles. Nothing when no file was changed since. */
export function RollBackSteps({ task, circles, wait = false }: { task: Task; circles: Circles; wait?: boolean }) {
  const { goBack, error } = useGoBack(task);
  const busy = useGoesBack(task.id) || wait;
  const { checkpoint_id: checkpointId, steps } = circles;
  if (!checkpointId || steps < 1) return null;
  return (
    <>
      <Button aria-disabled={busy} title="Its files go back to before the error, and it is paused" onClick={() => busy || goBack({ checkpointId, how: "files" })}>
        Roll back {plural(steps, "step")}
      </Button>
      {error && !busy && (
        <span role="alert" className="basis-full text-xs text-failed [overflow-wrap:anywhere]">
          {errorMessage(error)}
        </span>
      )}
    </>
  );
}
