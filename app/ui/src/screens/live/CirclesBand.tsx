import { useState } from "react";
import { Link } from "react-router";
import type { Circles, Task, WorkItem } from "@/bindings";
import { Button } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { StatusLabel } from "@/components/Status";
import { plural } from "@/lib/format";
import { taskPath } from "@/lib/tasks";
import { useKeepFocus } from "@/lib/useKeepFocus";
import { useSettled } from "@/lib/useSettled";
import { useDismissed } from "@/stores/circles";
import { Retry } from "../project/task/Decide";
import { RollBackSteps } from "../project/task/RollBackSteps";

function Band({ task, circles, more }: { task: Task; circles: Circles; more: number }) {
  const [retries, setRetries] = useState(false);
  const dismiss = useDismissed((s) => s.dismiss);
  const band = useKeepFocus<HTMLDivElement>();
  // It pushes the panes down, or takes the place of the one before.
  const wait = !useSettled();
  return (
    <div ref={band} className="band shrink-0" role="region" aria-label={`${task.key} stopped`}>
      <StatusLabel status="failed">
        <span>
          <Link className="lk" to={taskPath(task)}>
            {task.key}
          </Link>{" "}
          stopped
        </span>
      </StatusLabel>
      <span className="min-w-60 flex-1">
        {/* Only this is announced. The number of other tasks can change while the user reads. */}
        <span role="alert" className="line-clamp-3 [overflow-wrap:anywhere]" title={circles.error || undefined}>
          <span className="sr-only">{task.key} stopped. </span>
          {`The same error came back ${plural(circles.count, "time")}${circles.error ? `: "${circles.error}"` : "."}`}
        </span>
        {more > 0 && <span className="text-xs text-fg2">{plural(more, "more task")} after this one</span>}
      </span>
      <Button aria-disabled={wait} onClick={() => wait || setRetries(true)}>
        Retry with feedback
      </Button>
      <RollBackSteps task={task} circles={circles} wait={wait} />
      <Button variant="quiet" iconOnly aria-label={`Dismiss ${task.key}`} aria-disabled={wait} onClick={() => wait || dismiss(circles.run_id)}>
        <Icon name="x" />
      </Button>
      {retries && <Retry task={task} onClose={() => setRetries(false)} />}
    </div>
  );
}

/**
 * Says on Live that a session went in circles and was stopped, and what can be done. One task at a time, the one that
 * waits longest first: the panes keep their room.
 */
export function CirclesBand({ items }: { items: WorkItem[] }) {
  const closed = useDismissed((s) => s.runs);
  const open = items.flatMap(({ task, circles }) => (circles && !closed.has(circles.run_id) ? [{ task, circles }] : []));
  const [first] = open;
  return first ? <Band key={first.circles.run_id} {...first} more={open.length - 1} /> : null;
}
