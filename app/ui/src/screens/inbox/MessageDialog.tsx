import type { ProjectMessage } from "@/bindings";
import { Button, DecideButton } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { StatusLabel } from "@/components/Status";
import { formatRelative } from "@/lib/format";
import { useWorkNow } from "@/queries/hooks";
import { isOpen, useDecideMessage, useSendMessageNow } from "@/queries/messages";
import { messageStates, whatHappens } from "./messageWords";

/** One message between two projects: its words, who is told it, and what the user can do about that. */
export function MessageDialog({ workspaceId, message, names, onClose }: {
  workspaceId: string;
  message: ProjectMessage;
  /** The name of each project, by its id. */
  names: Map<string, string>;
  onClose: () => void;
}) {
  const work = useWorkNow(workspaceId).data;
  const decide = useDecideMessage();
  const send = useSendMessageNow();
  const { id, from, to_id, text, state, sent_at } = message;
  const isTakenBack = state === "taken_back";
  const to = names.get(to_id) ?? "another project";
  const isBusy = decide.isPending || send.isPending;
  // One that is checked reads nothing any more.
  const running = (work?.running ?? []).map((i) => i.task).filter((t) => t.project_id === to_id && t.status === "in_progress");
  const knowing = [...message.readers, ...message.on_its_way].map((t) => t.id);
  const canHear = isTakenBack ? [] : running.filter((t) => !knowing.includes(t.id));
  const { status, word } = messageStates[state];
  return (
    <Dialog
      open
      careful
      onOpenChange={(open) => !open && onClose()}
      title={`Message from ${names.get(from.project_id) ?? "another project"} to ${to}`}
      description={`${from.key}, ${from.title}, ${formatRelative(sent_at)}`}
      footer={
        <>
          <Button variant="quiet" onClick={onClose}>Close</Button>
          {isOpen(message) && (
            <DecideButton busy={isBusy} onDecide={() => decide.mutate({ id, tell: false }, { onSuccess: onClose })}>
              Dismiss
            </DecideButton>
          )}
          {!isOpen(message) && !isTakenBack && from.status !== "skipped" && (
            <DecideButton busy={isBusy} onDecide={() => decide.mutate({ id, tell: true })}>
              Tell the next task
            </DecideButton>
          )}
        </>
      }
    >
      <p className="code max-h-[40vh] overflow-auto rounded px-3 py-2 whitespace-pre-wrap" tabIndex={0} role="region" aria-label="The message">{text}</p>
      <div className="flex flex-col gap-1" role="status">
        <StatusLabel status={status}>{word}</StatusLabel>
        <p className="text-fg2">{whatHappens(message, to)}</p>
      </div>
      {canHear.length > 0 && (
        <div className="flex flex-col items-start gap-2">
          <p className="text-fg2">A task that runs now is told it only when you send it:</p>
          {canHear.map((task) => (
            <DecideButton key={task.id} title={task.title} busy={isBusy} onDecide={() => send.mutate({ id, taskId: task.id, key: task.key })}>
              {`Send to ${task.key} now`}
            </DecideButton>
          ))}
        </div>
      )}
    </Dialog>
  );
}
