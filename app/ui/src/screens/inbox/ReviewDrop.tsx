import { useEffect, useRef, useState, type ReactNode } from "react";
import { useNavigate, useSearchParams } from "react-router";
import { toast } from "sonner";
import type { LibraryItem, OpenDrop, ProjectSummary, ProposalLook } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { StatusDot } from "@/components/Status";
import { cn } from "@/lib/cn";
import { plural } from "@/lib/format";
import { useProjects } from "@/queries/hooks";
import { useAcceptAll, useDecide } from "@/queries/inbox";
import { useLibraryItems } from "@/queries/library";
import { useInboxStore } from "@/stores/inbox";
import { Notes } from "./DropScreen";
import { ProposalView } from "./ProposalView";
import { isAboutProgram, kindOf, stateOf } from "./words";

const stateIn = (look: ProposalLook) => look.proposal.state;

function Row({ look, open, onOpen }: { look: ProposalLook; open: boolean; onOpen: () => void }) {
  const isEdited = useInboxStore((s) => s.edits[look.proposal.id] !== undefined) && stateIn(look) === "open";
  const { status, word } = isEdited ? { status: "in_progress" as const, word: "being edited" } : stateOf(look);
  const { title } = look.proposal.draft;
  const about = `${kindOf(look.proposal.draft)}, ${word}`;
  const row = useRef<HTMLLIElement>(null);
  // The next one can be far down the list.
  useEffect(() => {
    if (open) row.current?.scrollIntoView?.({ block: "nearest" });
  }, [open]);
  return (
    <li ref={row}>
      <button
        type="button"
        className={cn("rowbtn flex min-h-14 items-center gap-2 p-2", open && "on")}
        aria-current={open || undefined}
        onClick={onOpen}
      >
        <StatusDot status={status}>{word}</StatusDot>
        <span className="min-w-0 flex-1">
          <span dir="auto" className="block truncate" title={title}>{title}</span>
          <span aria-hidden className="block truncate text-xs text-fg3" title={about}>{about}</span>
          <span className="sr-only">{kindOf(look.proposal.draft)}</span>
        </span>
      </button>
    </li>
  );
}

/** The next proposal that is not decided: the first one below `id`, or else the first of all. */
function nextOpen(all: ProposalLook[], id: string): string | undefined {
  const at = all.findIndex((l) => l.proposal.id === id);
  const waits = (l: ProposalLook) => stateIn(l) === "open";
  return (all.slice(at + 1).find(waits) ?? all.find(waits))?.proposal.id;
}

interface Props {
  open: OpenDrop;
  /** The way to the Inbox. */
  home: string;
  /** Deletes the whole drop. */
  deleteIt: ReactNode;
}

function Header({ open, home, deleteIt, onAccepted, onShow }: Props & {
  onAccepted: (now: OpenDrop) => void;
  /** Opens one of the proposals. */
  onShow: (id: string) => void;
}) {
  const { dropped } = open.entry;
  const isLibrary = dropped.kind === "alignment";
  const all = open.review.proposals;
  const acceptAll = useAcceptAll(dropped.id);
  const navigate = useNavigate();
  const left = all.filter((l) => stateIn(l) === "open").length;
  const accepted = all.filter((l) => stateIn(l) === "accepted");
  const doesFit = accepted.every((l) => !l.problem);
  const canApply = accepted.length > 0 && doesFit;
  const edits = useInboxStore((s) => s.edits);
  const run = () => {
    if (acceptAll.isPending || left === 0) return;
    const edited = all.find((l) => stateIn(l) === "open" && edits[l.proposal.id]);
    if (edited) {
      // Its old words would be accepted, and the new ones lost.
      toast.warning(`You are still changing "${edited.proposal.draft.title}". Save it or cancel first.`);
      return onShow(edited.proposal.id);
    }
    acceptAll.mutate(undefined, {
      onSuccess: (now) => {
        const stays = now.review.proposals.filter((l) => stateIn(l) === "open");
        const programs = stays.filter((l) => l.changes.some(isAboutProgram)).length;
        if (programs > 0) toast.warning(`${plural(programs, "proposal")} would ${isLibrary ? "remove" : "start"} a program. Look at the command first.`);
        if (stays.length > programs) {
          const misfits = stays.length - programs;
          toast.warning(`${plural(misfits, "proposal")} ${misfits === 1 ? "does" : "do"} not fit your library.`);
        }
        onAccepted(now);
      },
    });
  };
  if (dropped.state === "done") {
    return (
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <h1 dir="auto" className="min-w-0 truncate text-xl font-bold" title={dropped.name}>{dropped.name}</h1>
        <span className="text-fg2">Everything is decided</span>
        <span className="ml-auto flex flex-wrap items-center gap-2">
          {deleteIt}
          <LinkButton to={home}>Back to the Inbox</LinkButton>
        </span>
      </div>
    );
  }
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-2">
      <h1 dir="auto" className="min-w-0 truncate text-xl font-bold" title={dropped.name}>
        {`${plural(all.length, "proposal")} ${isLibrary ? "for your library" : `from ${dropped.name}`}`}
      </h1>
      <span role="status" className="text-fg2">{left > 0 ? `${left} left to review` : "All reviewed"}</span>
      <span className="ml-auto flex flex-wrap items-center gap-2">
        {deleteIt}
        <Button busy={acceptAll.isPending} aria-disabled={left === 0} onClick={run}>
          Accept all
        </Button>
        <Button
          variant="primary"
          aria-disabled={!canApply}
          title={doesFit ? undefined : "An accepted proposal does not fit the library any more"}
          onClick={() => canApply && navigate(`${home}/${dropped.id}/apply`)}
        >
          {`Apply ${accepted.length} accepted`}
        </Button>
      </span>
    </div>
  );
}

function Content({ open, home, deleteIt, items, projects }: Props & { items: LibraryItem[]; projects: ProjectSummary[] }) {
  const [params, setParams] = useSearchParams();
  const all = open.review.proposals;
  const asked = params.get("proposal");
  const shown = all.find((l) => l.proposal.id === asked) ?? all.find((l) => stateIn(l) === "open") ?? all[0];
  const decide = useDecide(open.entry.dropped.id);
  /** The proposal that was opened last, and how. */
  const [arrived, setArrived] = useState<{ id: string; how: "focus" | "view" } | null>(null);
  const show = (id: string | undefined, how: "focus" | "view" = "view") => {
    if (!id) return;
    setArrived({ id, how });
    setParams({ proposal: id }, { replace: true });
  };
  const newest = useRef<string | undefined>(undefined);
  useEffect(() => {
    newest.current = shown?.proposal.id;
  });
  if (!shown) return null;
  const { id } = shown.proposal;
  return (
    <>
      <Header
        open={open}
        home={home}
        deleteIt={deleteIt}
        onShow={show}
        onAccepted={(now) => {
          const isOpen = now.review.proposals.some((l) => l.proposal.id === newest.current && stateIn(l) === "open");
          if (!isOpen) show(nextOpen(now.review.proposals, ""));
        }}
      />
      <Notes notes={open.entry.dropped.notes} />
      <div className="grid grid-cols-[minmax(232px,288px)_minmax(0,1fr)] items-start gap-6 @max-[720px]:grid-cols-1">
        <ul className="beside border-t border-line" aria-label="Proposals">
          {all.map((look) => (
            <Row key={look.proposal.id} look={look} open={look === shown} onOpen={() => show(look.proposal.id)} />
          ))}
        </ul>
        <ProposalView
          key={id}
          dropId={open.entry.dropped.id}
          isLibrary={open.entry.dropped.kind === "alignment"}
          look={shown}
          items={items}
          projects={projects}
          arrives={arrived?.id === id ? arrived.how : undefined}
          busy={decide.isPending}
          onDecide={(decision) => {
            // It stays on the screen until the answer is there, also when it was only the first one that waits.
            if (asked !== id) setParams({ proposal: id }, { replace: true });
            decide.mutate(
              { id, decision },
              {
                onSuccess: (now) => {
                  // Who opened another one meanwhile stays there.
                  if (newest.current !== id) return;
                  const next = decision === "open" ? undefined : nextOpen(now.review.proposals, id);
                  show(next ?? id, "focus");
                },
              },
            );
          }}
        />
      </div>
    </>
  );
}

/** The proposals of a drop: what each one would change, and what the user says about it. */
export function ReviewDrop(props: Props) {
  const { workspace_id } = props.open.entry.dropped;
  const items = useLibraryItems(workspace_id);
  const projects = useProjects(workspace_id);
  const failed = [items, projects].find((q) => q.isError && !q.data);
  // A proposal names projects and items by their ids, so without them nobody could judge it.
  if (failed) return <ErrorState title="Could not load the library" error={failed.error} onRetry={() => void failed.refetch()} />;
  if (!items.data || !projects.data) return <LoadingState as="split" label="Loading the proposals" rows={8} />;
  return <Content {...props} items={items.data} projects={projects.data} />;
}
