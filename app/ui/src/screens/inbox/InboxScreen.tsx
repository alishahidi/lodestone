import { useEffect } from "react";
import { Link, useNavigate, useParams } from "react-router";
import type { InboxEntry } from "@/bindings";
import { ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { PageHeader } from "@/components/PageHeader";
import { Section, SectionEmpty } from "@/components/Section";
import { StatusDot, type Status } from "@/components/Status";
import { SureButton } from "@/components/SureButton";
import { formatRelative, plural } from "@/lib/format";
import { useDeleteDrop, useInbox } from "@/queries/inbox";
import { AlignButton } from "./AlignButton";
import { DropBox } from "./DropBox";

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
        <span className="block truncate" title={entry.dropped.name}>{entry.dropped.name}</span>
        <span className="block truncate text-xs text-fg3" title={about}>{about}</span>
      </span>
    </Link>
  );
}

function Lists({ entries, home }: { entries: InboxEntry[]; home: string }) {
  const remove = useDeleteDrop();
  const waiting = entries.filter((e) => e.dropped.state !== "done");
  const done = entries.filter((e) => e.dropped.state === "done");
  return (
    <>
      <Section title="Waiting" note={waiting.length > 0 ? waiting.length : undefined}>
        {waiting.length === 0 && <SectionEmpty>Nothing waits for you.</SectionEmpty>}
        <ul>
          {waiting.map((entry) => (
            <li key={entry.dropped.id} className="rowbtn flex">
              <Row entry={entry} to={`${home}/${entry.dropped.id}`} />
            </li>
          ))}
        </ul>
      </Section>
      {done.length > 0 && (
        <details>
          <summary className="cursor-pointer py-1 text-fg2">{`${done.length} done`}</summary>
          <ul>
            {done.map((entry) => (
              <li key={entry.dropped.id} className="flex items-center gap-2 border-b border-line">
                <Row entry={entry} to={`${home}/${entry.dropped.id}`} />
                <SureButton
                  sure="Delete it now"
                  label={`Delete ${entry.dropped.name}`}
                  busy={remove.isPending}
                  onConfirm={() => remove.mutate(entry.dropped, { onSuccess: () => document.getElementById("main")?.focus() })}
                >
                  Delete
                </SureButton>
              </li>
            ))}
          </ul>
        </details>
      )}
    </>
  );
}

/** Where anything can be dropped, and what waits for the user. */
export function InboxScreen() {
  const { ws = "" } = useParams();
  const navigate = useNavigate();
  const inbox = useInbox(ws);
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
          {inbox.data ? (
            <Lists entries={inbox.data} home={home} />
          ) : inbox.isError ? (
            <ErrorState title="Could not load the Inbox" error={inbox.error} onRetry={() => void inbox.refetch()} />
          ) : (
            <LoadingState label="Loading the Inbox" rows={5} />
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
