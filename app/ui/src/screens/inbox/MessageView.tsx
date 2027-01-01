import type { Project, ProjectMessage } from "@/bindings";
import { Button, DecideButton } from "@/components/Button";
import { StatusLabel } from "@/components/Status";
import { formatRelative } from "@/lib/format";
import { markPlace } from "@/lib/markPage";
import { useWorkNow } from "@/queries/hooks";
import { isOpen, useDecideMessage, useSendMessageNow } from "@/queries/messages";
import { useBeginTalk } from "../useBeginTalk";
import { messageStates, whatHappens } from "./messageWords";

/** Lets the other project act on a message at once, as a talk of its own. */
function DoItNow({ project, from, text }: { project: Project; from: string; text: string }) {
  const begin = useBeginTalk(project);
  return (
    <Button variant="primary" title="A talk begins in this project. Nothing lands without you." onClick={() => begin(`${from} says that something changed there:\n\n${text}\n\nLook what of it concerns ${project.name}, and adapt ${project.name} to it.`)}>
      {`Let ${project.name} do it now`}
    </Button>
  );
}

/** One message between two projects: its words, who is told it, and what the user can do about that. */
export function MessageView({ workspaceId, message, projects, onDone }: {
  workspaceId: string;
  message: ProjectMessage;
  projects: Project[];
  /** It was dismissed. */
  onDone: () => void;
}) {
  const work = useWorkNow(workspaceId).data;
  const decide = useDecideMessage();
  const send = useSendMessageNow();
  const { id, from, to_id, text, state, sent_at } = message;
  const isTakenBack = state === "taken_back";
  const nameOf = (project: string) => projects.find((p) => p.id === project)?.name ?? "another project";
  const target = projects.find((p) => p.id === to_id);
  const to = nameOf(to_id);
  const isBusy = decide.isPending || send.isPending;
  // One that is checked reads nothing any more.
  const running = (work?.running ?? []).map((i) => i.task).filter((t) => t.project_id === to_id && t.status === "in_progress");
  const knowing = [...message.readers, ...message.on_its_way].map((t) => t.id);
  const canHear = isTakenBack ? [] : running.filter((t) => !knowing.includes(t.id));
  const { status, word } = messageStates[state];
  const dismiss = () => {
    const isStill = markPlace();
    decide.mutate({ id, tell: false }, { onSuccess: () => void (isStill() && onDone()) });
  };
  const title = `Message from ${nameOf(from.project_id)} to ${to}`;
  return (
    <section aria-label={title} className="flex max-w-[720px] min-w-0 flex-col gap-4">
      <div className="min-w-0">
        <h2 dir="auto" className="text-base font-bold wrap-anywhere">{title}</h2>
        <p className="text-fg2 wrap-anywhere">{from.key}, <bdi>{from.title}</bdi>, {formatRelative(sent_at)}</p>
      </div>
      <p className="code rounded px-3 py-2 whitespace-pre-wrap" role="region" aria-label="The message">{text}</p>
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
      <div className="flex flex-wrap items-center gap-2">
        {isOpen(message) && target && <DoItNow project={target} from={nameOf(from.project_id)} text={text} />}
        {isOpen(message) && <DecideButton busy={isBusy} onDecide={dismiss}>Dismiss</DecideButton>}
        {!isOpen(message) && !isTakenBack && from.status !== "skipped" && <DecideButton busy={isBusy} onDecide={() => decide.mutate({ id, tell: true })}>Tell the next task</DecideButton>}
      </div>
    </section>
  );
}
