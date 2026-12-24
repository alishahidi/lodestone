import { useEffect, useRef, type MouseEvent, type ReactNode } from "react";
import type { ItemBody, LibraryItem, ProjectSummary, ProposalLook, ProposalState } from "@/bindings";
import { Button } from "@/components/Button";
import { DiffView } from "@/components/DiffView";
import { Icon } from "@/components/Icon";
import { StatusLabel, type Status } from "@/components/Status";
import { moments } from "@/screens/library/BodyFields";
import { programOf, startsProgram } from "@/screens/library/kinds";
import { useInboxStore } from "@/stores/inbox";
import { EditProposal } from "./EditProposal";
import { filesOf, isAboutProgram, linesOf, sureness, whereOf, type Names } from "./words";

function Band({ status, word, children }: { status: Status; word: string; children: ReactNode }) {
  return (
    <div className="band">
      <StatusLabel status={status}>{word}</StatusLabel>
      <span className="min-w-0 flex-1 wrap-anywhere">{children}</span>
    </div>
  );
}

/** When Claude Code runs what an item starts. */
function whenOf(body: ItemBody): string {
  if (body.kind === "hook") return `${moments[body.event] ?? `at ${body.event}`}${body.matcher ? `, for ${body.matcher}` : ""}`;
  return body.kind === "mcp_server" ? "in each session" : `each time the ${body.kind} is used`;
}

/** Says plainly what an accepted proposal would run, or what would not run any more: a stranger can have written what was dropped. */
function Program({ body, goes }: { body: ItemBody; goes: boolean }) {
  const when = whenOf(body);
  return (
    <Band status="needs_human" word={goes ? "Removes a program" : "Starts a program"}>
      {goes
        ? `Claude Code runs this on your computer ${when} now, and would not do it any more.`
        : `Claude Code would run this on your computer ${when}, without asking. Accept it only when you know what it does.`}
      <code className="mt-1 block whitespace-pre-wrap text-fg" aria-label="Command">
        {programOf(body)}
      </code>
    </Band>
  );
}

function About({ look, isLibrary, names, items }: { look: ProposalLook; isLibrary: boolean; names: Names; items: LibraryItem[] }) {
  const { excerpt, place, is_quoted } = look.proposal.draft;
  const files = filesOf(look.changes);
  const rows: [string, ReactNode][] = [
    ["Goes to", whereOf(look.proposal.draft, names, items)],
    ...(files.length > 0 ? [["File", files.join(", ")] as [string, ReactNode]] : []),
    [
      isLibrary ? "It says now" : "It says",
      <>
        {`"${excerpt}"`}
        <span className="block text-xs text-fg3">
          {is_quoted ? place : `${place}. Claude Code read this there, and nobody has checked the words.`}
        </span>
      </>,
    ],
  ];
  return (
    <dl className="m-0 grid grid-cols-[96px_minmax(0,1fr)] gap-x-4 gap-y-1">
      {rows.map(([word, value]) => (
        <div key={word} className="contents">
          <dt className="text-fg3">{word}</dt>
          <dd className="m-0 wrap-anywhere">{value}</dd>
        </div>
      ))}
    </dl>
  );
}

function Bands({ look, items }: { look: ProposalLook; items: LibraryItem[] }) {
  const { proposal: { draft, state }, problem, changes } = look;
  const { overlap, question } = draft;
  if (state === "applied") return null;
  const programs = changes.filter(isAboutProgram);
  const other = overlap && items.find((i) => i.id === overlap.item_id);
  return (
    <>
      {problem && (
        <Band status="failed" word="Does not fit">
          {`${problem} Edit it, or reject it.`}
        </Band>
      )}
      {programs.map(({ before, after }, i) => {
        const goes = !after || !startsProgram(after);
        const body = goes ? before : after;
        return body && <Program key={i} body={body} goes={goes} />;
      })}
      {overlap && (
        <Band status="blocked" word="Overlap">
          {`${other ? `With "${other.name}". ` : ""}${overlap.why}`}
          {overlap.merge && <span className="block text-fg2">{`Suggested merge: ${overlap.merge}`}</span>}
        </Band>
      )}
      {question && (
        <Band status="needs_human" word="Check this">
          {question}
        </Band>
      )}
    </>
  );
}

/** What can be done with a proposal in its state. */
function Actions({ look, busy, onEdit, onDecide }: {
  look: ProposalLook;
  busy: boolean;
  onEdit: () => void;
  onDecide: (decision: ProposalState) => void;
}) {
  const { proposal: { state }, problem } = look;
  // The second half of a double click would decide the next proposal, which nobody has read.
  const decide = (e: MouseEvent, decision: ProposalState) => !busy && e.detail < 2 && onDecide(decision);
  if (state === "applied") return <StatusLabel status="done">applied</StatusLabel>;
  if (state !== "open") {
    return (
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <StatusLabel status={state === "accepted" ? "done" : "skipped"}>{state}</StatusLabel>
        <Button aria-disabled={busy} onClick={(e) => decide(e, "open")}>
          Decide again
        </Button>
      </div>
    );
  }
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-2">
      <Button
        variant="primary"
        busy={busy} aria-disabled={Boolean(problem)}
        title={problem ? "It does not fit the library" : undefined}
        onClick={(e) => !problem && decide(e, "accepted")}
      >
        <Icon name="check" />
        Accept
      </Button>
      <Button onClick={onEdit}>Edit</Button>
      <Button variant="quietDanger" aria-disabled={busy} onClick={(e) => decide(e, "rejected")}>
        Reject
      </Button>
    </div>
  );
}

/** One proposal: where it goes, the words it comes from, and what it changes. Mount it anew for another one. */
export function ProposalView({ dropId, isLibrary, look, items, projects, arrives, busy, onDecide }: {
  dropId: string;
  /** The library itself was read, and nothing that somebody dropped. */
  isLibrary: boolean;
  look: ProposalLook;
  /** The library as it is now. */
  items: LibraryItem[];
  projects: ProjectSummary[];
  /** The user chose it, so it comes into view. With "focus" the button that had the keyboard is gone with the last one. */
  arrives: "focus" | "view" | undefined;
  busy: boolean;
  onDecide: (decision: ProposalState) => void;
}) {
  const { id, draft, state } = look.proposal;
  const edit = useInboxStore((s) => s.edits[id]);
  const setEdit = useInboxStore((s) => s.setEdit);
  const heading = useRef<HTMLHeadingElement>(null);
  // Also when only its buttons changed, so the state is asked too.
  useEffect(() => {
    if (arrives === "focus") heading.current?.focus();
    if (arrives === "view") heading.current?.scrollIntoView?.({ block: "nearest" });
  }, [arrives, state]);
  const names: Names = Object.fromEntries(projects.map(({ project }) => [project.id, project.name]));
  const isEditing = edit !== undefined && state === "open";
  const wasEditing = useRef(isEditing);
  useEffect(() => {
    // The form is gone, and what had the keyboard with it.
    if (wasEditing.current && !isEditing) heading.current?.focus();
    wasEditing.current = isEditing;
  }, [isEditing]);
  return (
    <article className="flex min-w-0 flex-col gap-4" aria-label={draft.title}>
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <h2 ref={heading} tabIndex={-1} className="min-w-0 text-base font-bold wrap-anywhere">
          {draft.title}
        </h2>
        <StatusLabel status={sureness[draft.confidence]} className="ml-auto">{`Confidence: ${draft.confidence}`}</StatusLabel>
      </div>
      <About look={look} isLibrary={isLibrary} names={names} items={items} />
      <Bands look={look} items={items} />
      {isEditing ? (
        <EditProposal dropId={dropId} id={id} draft={edit} items={items} projects={projects} onChange={(next) => setEdit(id, next)} />
      ) : (
        <>
          <DiffView lines={linesOf(look, names, items)} label={`What ${draft.title} changes`} wraps />
          <Actions look={look} busy={busy} onEdit={() => setEdit(id, draft)} onDecide={onDecide} />
        </>
      )}
    </article>
  );
}
