import { useEffect, useState } from "react";
import { Link, useNavigate, useParams } from "react-router";
import type { InboxEntry, ProjectMessage } from "@/bindings";
import { ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { PageHeader } from "@/components/PageHeader";
import { Section, SectionEmpty } from "@/components/Section";
import { StatusDot, type Status } from "@/components/Status";
import { SureButton } from "@/components/SureButton";
import { formatRelative, plural } from "@/lib/format";
import { useProjects } from "@/queries/hooks";
import { useDeleteDrop, useInbox } from "@/queries/inbox";
import { isOpen, useMessages } from "@/queries/messages";
import { AlignButton } from "./AlignButton";
import { DropBox } from "./DropBox";
import { MessageDialog } from "./MessageDialog";
import { messageStates } from "./messageWords";

/** How far a drop is: a glyph, its word and a line about it. */
function stateOf({ dropped: { kind, state, open, proposals, problem, created_at }, reading }: InboxEntry): { status: Status; word: string; about: string } {
  const from = `from ${formatRelative(created_at)}`;
  if (reading) return { status: "in_progress", word: "is read", about: `Claude Code is reading it, ${from}` };
  if (state === "unread" && problem) return { status: "failed", word: "failed", about: `could not be read, ${from}` };
  if (state === "unread") return { status: "todo", word: "not read", about: `not read yet, ${from}` };
  const nothing = kind === "alignment" ? "nothing to change" : "nothing to keep";
  if (state === "done") return { status: "done", word: "done", about: `${proposals > 0 ? plural(proposals, "proposal") : nothing}, ${from}` };
  if (open === 0) return { status: "ready", word: "to apply", about: `reviewed, not applied yet, ${from}` };
  return { status: "needs_human", word: "to review", about: `${open < proposals ? `${open} of ${plural(proposals, "proposal")} left` : plural(proposals, "proposal")}, ${from}` };
}

function Row({ entry, to }: { entry: InboxEntry; to: string }) {
  const { status, word, about } = stateOf(entry);
  return (
    <Link to={to} className="flex min-h-14 min-w-0 flex-1 items-center gap-2">
      <StatusDot status={status}>{word}</StatusDot>
      <span className="min-w-0 flex-1">
        <span dir="auto" className="block truncate" title={entry.dropped.name}>{entry.dropped.name}</span>
        <span dir="auto" className="block truncate text-xs text-fg3" title={about}>{about}</span>
      </span>
    </Link>
  );
}

/** What a task of one project told another one. It opens over the Inbox, because there is nothing to review. */
function MessageRow({ message, names, onOpen }: { message: ProjectMessage; names: Map<string, string>; onOpen: () => void }) {
  const { status, word } = messageStates[message.state];
  const title = `Message from ${names.get(message.from.project_id) ?? "another project"}`;
  const about = `to ${names.get(message.to_id) ?? "another project"}: ${message.text.split("\n")[0]}`;
  return (
    <button
      type="button"
      aria-label={`${title}, ${word}, ${about}`}
      className="rowbtn flex min-h-14 w-full min-w-0 items-center gap-2 text-left"
      onClick={onOpen}
    >
      <StatusDot status={status}>{word}</StatusDot>
      <span className="min-w-0 flex-1">
        <span className="flex min-w-0 gap-2">
          <span className="min-w-0 flex-1 truncate" title={title}>{title}</span>
          <span aria-hidden className="shrink-0 text-xs text-fg3">{word}</span>
        </span>
        <span dir="auto" className="block truncate text-xs text-fg3" title={about}>{about}</span>
      </span>
    </button>
  );
}

type Item = { id: string; at: number; entry: InboxEntry } | { id: string; at: number; message: ProjectMessage };

/** Drops and messages as one list, the newest first. */
function inOrder(entries: InboxEntry[], messages: ProjectMessage[]): Item[] {
  const items: Item[] = [
    ...entries.map((entry) => ({ id: entry.dropped.id, at: entry.dropped.created_at, entry })),
    ...messages.map((message) => ({ id: message.id, at: message.sent_at, message })),
  ];
  return items.sort((a, b) => b.at - a.at);
}

function Lists({ workspaceId, entries, messages, areAllHere, home }: {
  workspaceId: string;
  entries: InboxEntry[];
  messages: ProjectMessage[];
  /** False while the messages are read, and when they could not be read. */
  areAllHere: boolean;
  home: string;
}) {
  const remove = useDeleteDrop();
  const [openId, setOpenId] = useState<string | null>(null);
  const names = new Map(useProjects(workspaceId).data?.map(({ project }) => [project.id, project.name]));
  const isDone = (e: InboxEntry) => e.dropped.state === "done";
  const waiting = inOrder(entries.filter((e) => !isDone(e)), messages.filter(isOpen));
  const done = inOrder(entries.filter(isDone), messages.filter((m) => !isOpen(m)));
  // It can be gone: a message goes with the work that it is about.
  const open = messages.find((m) => m.id === openId);
  const row = (message: ProjectMessage) => <MessageRow message={message} names={names} onOpen={() => setOpenId(message.id)} />;
  return (
    <>
      <Section title="Waiting" note={waiting.length > 0 ? waiting.length : undefined}>
        {waiting.length === 0 && <SectionEmpty>{areAllHere ? "Nothing waits for you." : "Nothing that was dropped waits for you."}</SectionEmpty>}
        <ul>
          {waiting.map((item) =>
            "message" in item ? (
              <li key={item.id}>{row(item.message)}</li>
            ) : (
              <li key={item.id} className="rowbtn flex">
                <Row entry={item.entry} to={`${home}/${item.id}`} />
              </li>
            ),
          )}
        </ul>
      </Section>
      {done.length > 0 && (
        <details>
          <summary className="cursor-pointer py-1 text-fg2">{`${done.length} done`}</summary>
          <ul>
            {done.map((item) =>
              "message" in item ? (
                <li key={item.id}>{row(item.message)}</li>
              ) : (
                <li key={item.id} className="flex items-center gap-2 border-b border-line">
                  <Row entry={item.entry} to={`${home}/${item.id}`} />
                  <SureButton
                    sure="Delete it now"
                    label={`Delete ${item.entry.dropped.name}`}
                    busy={remove.isPending}
                    onConfirm={() => remove.mutate(item.entry.dropped, { onSuccess: () => document.getElementById("main")?.focus() })}
                  >
                    Delete
                  </SureButton>
                </li>
              ),
            )}
          </ul>
        </details>
      )}
      {open && <MessageDialog workspaceId={workspaceId} message={open} names={names} onClose={() => setOpenId(null)} />}
    </>
  );
}

/** Where anything can be dropped, and what waits for the user. */
export function InboxScreen() {
  const { ws = "" } = useParams();
  const navigate = useNavigate();
  const inbox = useInbox(ws);
  const messages = useMessages(ws);
  const home = `/w/${ws}/inbox`;
  useEffect(() => {
    // The button that led here is gone with its screen.
    if (document.activeElement === document.body) document.getElementById("main")?.focus();
  }, []);
  return (
    <>
      <PageHeader title="Inbox" note="Drop anything. Lodestone turns it into rules, hooks, links and tasks you can review." />
      <div className="cols grid-cols-[minmax(0,1.6fr)_minmax(0,1fr)] max-[900px]:grid-cols-1">
        <DropBox
          key={ws}
          workspaceId={ws}
          onRead={(id) => navigate(`${home}/${id}`)}
          onSetup={(address) => navigate(`/w/${ws}/library/packs`, { state: { address } })}
        />
        <div className="flex min-w-0 flex-col gap-6">
          <OldData title="Could not load the Inbox again" query={{ ...inbox, isError: inbox.isError && Boolean(inbox.data) }} />
          {messages.isError && (
            <ErrorState title="Could not load the messages between projects" error={messages.error} onRetry={() => void messages.refetch()} />
          )}
          {inbox.data ? (
            <Lists key={ws} workspaceId={ws} entries={inbox.data} messages={messages.data ?? []} areAllHere={messages.data !== undefined} home={home} />
          ) : inbox.isError ? (
            <ErrorState title="Could not load the Inbox" error={inbox.error} onRetry={() => void inbox.refetch()} />
          ) : (
            <LoadingState as="list" label="Loading the Inbox" rows={5} />
          )}
          <Section title="Tidy up">
            <div className="flex min-w-0 flex-col items-start gap-3 py-3">
              <p className="text-fg2">
                Merge duplicates, fix contradictions and tighten the wording across the whole library, as one change you review.
              </p>
              <AlignButton key={ws} workspaceId={ws} />
            </div>
          </Section>
        </div>
      </div>
    </>
  );
}
