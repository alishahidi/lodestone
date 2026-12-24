import type { Task } from "@/bindings";
import { Button } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { errorMessage } from "@/lib/errors";
import { isResearch } from "@/lib/tasks";
import { useByHand, useGiveBack } from "@/queries/byHand";
import { useProject } from "@/queries/hooks";

const canTake = ["ready", "paused", "needs_human", "failed"];

/** Goes on with a task in the user's own terminal, and gives it back. */
export function ByHand({ task }: { task: Task }) {
  const open = useByHand(task);
  const back = useGiveBack(task);
  const project = useProject(task.project_id).data;
  const mine = task.status === "with_you";
  if (isResearch(task) || (!mine && !canTake.includes(task.status))) return null;
  // It could start at any moment.
  const why = task.status === "ready" && project?.status === "running" ? "Pause the project first: Lodestone can start this task at any moment" : undefined;
  const error = back.error ?? open.error;
  return (
    <>
      <Button
        aria-disabled={Boolean(why) || open.isPending}
        why={why}
        title={why ?? "Opens a terminal in the task's folder, with its session and its guard. Lodestone does nothing there meanwhile."}
        onClick={() => why || open.isPending || open.mutate()}
      >
        <Icon name="edit" />
        {mine ? "Open it again" : "Go on by hand"}
      </Button>
      {mine && (
        <Button variant="primary" disabled={back.isPending} onClick={() => back.mutate()}>
          Give it back
        </Button>
      )}
      {error && (
        <p role="alert" className="basis-full text-failed">
          {errorMessage(error)}
        </p>
      )}
    </>
  );
}
