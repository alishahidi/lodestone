import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Link, useNavigate, useParams, useSearchParams } from "react-router";
import type { InboxEntry, ProjectMessage } from "@/bindings";
import { EmptyState, ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { Panes } from "@/components/Panes";
import { Section, SectionEmpty } from "@/components/Section";
import { StatusDot, type Status } from "@/components/Status";
import { SureButton } from "@/components/SureButton";
import { cn } from "@/lib/cn";
import { formatRelative, plural } from "@/lib/format";
import { useProjects } from "@/queries/hooks";
import { useDeleteDrop, useInbox } from "@/queries/inbox";
import { isOpen, useMessages } from "@/queries/messages";
import { AlignButton } from "./AlignButton";
import { DropBox } from "./DropBox";
import { DropScreen } from "./DropScreen";
import { MessageView } from "./MessageView";
import { messageStates } from "./messageWords";

/** How far a drop is: a glyph, its word and a line about it. */
function stateOf({ dropped: { kind, state, open, proposals, problem, created_at }, reading }: InboxEntry): { status: Status; word: string; about: string } {
  const from = `from ${formatRelative(created_at)}`;
  if (reading) return { status: "in_progress", word: "is read", about: `Claude Code is reading it, ${from}` };
  if (state === "unread" && problem) return { status: "failed", word: "failed", about: `could not be read, ${from}` };
  if (state === "unread") return { status: "todo", word: "not read", about: `not read yet, ${from}` };
  const nothing = kind === "dropped" ? "nothing to keep" : "nothing to change";
  if (state === "done") return { status: "done", word: "done", about: `${proposals > 0 ? plural(proposals, "proposal") : nothing}, ${from}` };
  if (open === 0) return { status: "ready", word: "to apply", about: `reviewed, not applied yet, ${from}` };
  return { status: "needs_human", word: "to review", about: `${open < proposals ? `${open} of ${plural(proposals, "proposal")} left` : plural(proposals, "proposal")}, ${from}` };
}

function Row({ entry, to, isOn }: { entry: InboxEntry; to: string; isOn: boolean }) {
  const { status, word, about } = stateOf(entry);
  return (
    <Link to={to} aria-current={isOn || undefined} className="flex min-h-14 min-w-0 flex-1 items-center gap-2">
      <StatusDot status={status}>{word}</StatusDot>
      <span className="min-w-0 flex-1">
        <span dir="auto" className="block truncate" title={entry.dropped.name}>{entry.dropped.name}</span>
        <span dir="auto" className="block truncate text-xs text-fg3" title={about}>{about}</span>
      </span>
    </Link>
  );
}

/** What a task of one project told another one. */
function MessageRow({ message, names, isOn, onOpen }: { message: ProjectMessage; names: Map<string, string>; isOn: boolean; onOpen: () => void }) {
  const { status, word } = messageStates[message.state];
  const title = `Message from ${names.get(message.from.project_id) ?? "another project"}`;
  const about = `to ${names.get(message.to_id) ?? "another project"}: ${message.text.split("\n")[0]}`;
  return (
    <button
      type="button"
      aria-label={`${title}, ${word}, ${about}`}
      aria-pressed={isOn}
      className={cn("rowbtn flex min-h-14 w-full min-w-0 items-center gap-2 text-left", isOn && "on")}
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

function Lists({ workspaceId, entries, messages, areAllHere, home, openId, onMessage }: {
  workspaceId: string;
  entries: InboxEntry[];
  messages: ProjectMessage[];
  /** False while the messages are read, and when they could not be read. */
  areAllHere: boolean;
  home: string;
  /** What is open beside the list. */
  openId: string | undefined;
  onMessage: (id: string) => void;
}) {
  const remove = useDeleteDrop();
  const names = new Map(useProjects(workspaceId).data?.map(({ project }) => [project.id, project.name]));
  const isDone = (e: InboxEntry) => e.dropped.state === "done";
  const waiting = inOrder(entries.filter((e) => !isDone(e)), messages.filter(isOpen));
  const done = inOrder(entries.filter(isDone), messages.filter((m) => !isOpen(m)));
  const row = (message: ProjectMessage) => <MessageRow message={message} names={names} isOn={message.id === openId} onOpen={() => onMessage(message.id)} />;
  return (
    <>
      <Section title="Waiting" note={waiting.length > 0 ? waiting.length : undefined}>
        {waiting.length === 0 && <SectionEmpty>{areAllHere ? "Nothing waits for you." : "Nothing that was dropped waits for you."}</SectionEmpty>}
        <ul>
          {waiting.map((item) =>
            "message" in item ? (
              <li key={item.id}>{row(item.message)}</li>
            ) : (
              <li key={item.id} className={cn("rowbtn flex", item.id === openId && "on")}>
                <Row entry={item.entry} to={`${home}/${item.id}`} isOn={item.id === openId} />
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
                  <Row entry={item.entry} to={`${home}/${item.id}`} isOn={item.id === openId} />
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
    </>
  );
}

/** The Inbox as a place: something new and what waits at the left, and one of them open beside it. */
function InboxPlace({ workspaceId: ws, openId, label, isMainOpen, children }: {
  workspaceId: string;
  /** The message or the drop that is open. */
  openId: string | undefined;
  /** What the open part is called. */
  label: string;
  isMainOpen: boolean;
  children: ReactNode;
}) {
  const navigate = useNavigate();
  const inbox = useInbox(ws);
  const messages = useMessages(ws);
  const home = `/w/${ws}/inbox`;
  const left = (
    <div key={ws} className="scroll flex flex-1 flex-col gap-4 p-3">
      <DropBox workspaceId={ws} onRead={(id) => navigate(`${home}/${id}`)} onSetup={(address) => navigate(`/w/${ws}/library/packs`, { state: { address } })} />
      <OldData title="Could not load the Inbox again" query={{ ...inbox, isError: inbox.isError && Boolean(inbox.data) }} />
      {messages.isError && (
        <ErrorState title="Could not load the messages between projects" error={messages.error} onRetry={() => void messages.refetch()} />
      )}
      {inbox.data ? (
        <Lists
          workspaceId={ws} entries={inbox.data} messages={messages.data ?? []} areAllHere={messages.data !== undefined} home={home} openId={openId}
          onMessage={(id) => void navigate(`${home}?message=${id}`)}
        />
      ) : inbox.isError ? (
        <ErrorState title="Could not load the Inbox" error={inbox.error} onRetry={() => void inbox.refetch()} />
      ) : (
        <LoadingState as="list" label="Loading the Inbox" rows={5} />
      )}
      <Section title="Tidy up">
        <div className="flex min-w-0 flex-col items-start gap-3 py-3">
          <p className="text-fg2">Merge duplicates and fix contradictions across the whole library, as one change you review.</p>
          <AlignButton workspaceId={ws} />
        </div>
      </Section>
    </div>
  );
  return (
    <div className="place">
      <div className="placehead">
        <h1 className="font-bold">Inbox</h1>
        <span className="min-w-0 truncate text-fg2">Drop anything. It becomes rules, links and tasks that you review</span>
      </div>
      <Panes name="inbox" left={left} leftLabel="Inbox" leftWidth={340} main={<div className="scroll @container flex flex-1 flex-col gap-4 p-4">{children}</div>} mainLabel={label} isMainOpen={isMainOpen} onBack={() => void navigate(home)} />
    </div>
  );
}

/** Where anything can be dropped, what waits for the user, and one of them open: a drop, or a message. */
export function InboxScreen() {
  const { ws = "", drop } = useParams();
  const navigate = useNavigate();
  const wanted = useSearchParams()[0].get("message");
  const messages = useMessages(ws).data;
  const entries = useInbox(ws).data;
  const projects = useProjects(ws).data;
  const all = useMemo(() => (projects ?? []).map((p) => p.project), [projects]);
  // Without a choice the newest one is open. It stays open when a newer one arrives: a click must not land on another.
  const [first, setFirst] = useState<{ ws: string; id: string } | null>(null);
  const newest = messages?.filter(isOpen).sort((a, b) => b.sent_at - a.sent_at)[0];
  const kept = first?.ws === ws ? messages?.find((m) => m.id === first.id) : undefined;
  if (!kept && newest && (first?.ws !== ws || first.id !== newest.id)) setFirst({ ws, id: newest.id });
  const open = wanted ? messages?.find((m) => m.id === wanted) : (kept ?? newest);
  useEffect(() => {
    // What led here can be gone with its part of the screen.
    if (document.activeElement === document.body) document.getElementById("main")?.focus();
  }, [drop, open?.id, wanted]);
  const label = drop ? (entries?.find((e) => e.dropped.id === drop)?.dropped.name ?? "Something dropped") : "Message";
  return (
    <InboxPlace workspaceId={ws} openId={drop ?? open?.id} label={label} isMainOpen={drop !== undefined || wanted !== null}>
      {drop ? (
        <DropScreen key={drop} drop={drop} home={`/w/${ws}/inbox`} />
      ) : open ? (
        <MessageView key={open.id} workspaceId={ws} message={open} projects={all} onDone={() => (setFirst(null), void navigate(`/w/${ws}/inbox`, { replace: true }))} />
      ) : wanted && messages ? (
        <EmptyState text="This message is gone. The others are in the list." />
      ) : (
        <EmptyState text="Nothing is open. What you drop and what your projects tell each other opens here." />
      )}
    </InboxPlace>
  );
}
