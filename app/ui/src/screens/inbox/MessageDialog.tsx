import type { ProjectMessage } from "@/bindings";
import { Button } from "@/components/Button";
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
  const to = names.get(to_id) ?? "another project";
  const isBusy = decide.isPending || send.isPending;
  // One that is checked reads nothing any more.
  const running = (work?.running ?? []).map((i) => i.task).filter((t) => t.project_id === to_id && t.status === "in_progress");
  const canHear = running.filter((t) => !message.readers.some((r) => r.id === t.id));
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
            <Button aria-disabled={isBusy} onClick={() => !isBusy && decide.mutate({ id, tell: false }, { onSuccess: onClose })}>
              Dismiss
            </Button>
          )}
          {!isOpen(message) && from.status !== "skipped" && (
            <Button aria-disabled={isBusy} onClick={() => !isBusy && decide.mutate({ id, tell: true })}>
              Tell the next task
            </Button>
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
            <Button
              key={task.id}
              title={task.title}
              aria-disabled={isBusy}
              onClick={() => !isBusy && send.mutate({ id, taskId: task.id, key: task.key })}
            >
              {`Send to ${task.key} now`}
            </Button>
          ))}
        </div>
      )}
    </Dialog>
  );
}
