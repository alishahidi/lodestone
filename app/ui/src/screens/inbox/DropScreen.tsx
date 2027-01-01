import { useEffect, type ReactNode } from "react";
import { Link, useNavigate } from "react-router";
import type { InboxDrop, OpenDrop } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { ErrorState, LoadingState, OldData, Skeleton } from "@/components/Feedback";
import { PageHeader } from "@/components/PageHeader";
import { StatusLabel } from "@/components/Status";
import { SureButton } from "@/components/SureButton";
import { errorMessage, isAppError } from "@/lib/errors";
import { markPage } from "@/lib/markPage";
import { useHealth } from "@/queries/hooks";
import { useDeleteDrop, useInboxDrop, useReadDrop, useReading, useStopReading } from "@/queries/inbox";
import { WhatItDoes } from "@/components/WhatItDoes";
import { Elapsed, progressText } from "@/screens/project/plan/Progress";
import { listenForReading, useInboxStore } from "@/stores/inbox";
import { ReviewDrop } from "./ReviewDrop";

/** What the user should know about a drop, such as a file that was left out. */
export function Notes({ notes }: { notes: string[] }) {
  if (notes.length === 0) return null;
  return (
    <ul className="text-fg2" aria-label="Notes">
      {notes.map((note, i) => (
        <li key={i} className="py-1 wrap-anywhere">
          {note}
        </li>
      ))}
    </ul>
  );
}

/** While Claude Code reads. Mounted only then, so "Stopping" is forgotten after it. */
function Reading({ dropped }: { dropped: InboxDrop }) {
  const run = useInboxStore((s) => s.runs[dropped.id]);
  const stop = useStopReading(dropped.id);
  const isLibrary = dropped.kind === "alignment";
  const isStopping = stop.isPending || stop.isSuccess;
  useEffect(() => {
    // The window can have been loaded again since the reading began.
    listenForReading().catch(() => undefined);
  }, []);
  return (
    <>
      <PageHeader title={`Reading ${isLibrary ? "your library" : dropped.name}`}>
        <Button busy={isStopping} onClick={() => stop.mutate()}>
          Stop
        </Button>
      </PageHeader>
      <div className="flex min-w-0 flex-col">
        <div role="status">
          <StatusLabel status="in_progress" className="whitespace-normal">
            {progressText(run, isLibrary ? "Claude Code looks for what is said twice, and for what disagrees" : "Claude Code reads it and compares it with your library")}
          </StatusLabel>
        </div>
        <Elapsed run={run} />
      </div>
      <WhatItDoes runId={run?.run_id} isLive className="max-w-[800px]" />
      <Notes notes={dropped.notes} />
      <p className="text-fg2">You can go on with something else. The proposals wait for you in the Inbox.</p>
      <div className="flex max-w-[640px] flex-col gap-4">
        <Skeleton width="64%" />
        <Skeleton width="88%" />
        <Skeleton width="72%" />
      </div>
    </>
  );
}

/** Something that nobody has read, that could not be read, or in which nothing was found. */
function Unread({ dropped, home, children }: { dropped: InboxDrop; home: string; children: ReactNode }) {
  const read = useReadDrop();
  const error = useReading(dropped.id)?.error;
  const claudeMissing = useHealth().data?.claude.found === false;
  const isCancelled = isAppError(error) && error.code === "cancelled";
  const problem = error && !isCancelled ? errorMessage(error) : dropped.problem;
  const foundNothing = dropped.state === "done";
  return (
    <>
      <PageHeader title={dropped.name} />
      {problem ? (
        <div className="band" role="alert">
          <StatusLabel status="failed">Could not read it</StatusLabel>
          <span className="min-w-0 flex-1 wrap-anywhere">{problem}</span>
        </div>
      ) : (
        <p className="text-fg2">
          {isCancelled
            ? "You stopped it. Nothing was kept of the reading."
            : foundNothing
              ? `${dropped.kind === "wish" ? "Your words are" : "What you dropped is"} kept until you delete ${dropped.kind === "wish" ? "them" : "it"}, so Claude Code can read ${dropped.kind === "wish" ? "them" : "it"} again.`
              : `Claude Code has not read ${dropped.kind === "alignment" ? "your library" : "this"} yet.`}
        </p>
      )}
      <Notes notes={dropped.notes} />
      <div className="flex flex-wrap gap-2">
        {foundNothing && (
          <LinkButton variant="primary" to={dropped.kind === "wish" ? home.replace(/inbox$/, "library") : home}>
            {dropped.kind === "wish" ? "Say it in other words" : "Drop something else"}
          </LinkButton>
        )}
        <Button variant={foundNothing ? "default" : "primary"} disabled={claudeMissing} onClick={() => read.mutate(dropped.id)}>
          {problem || foundNothing ? "Read again" : "Read it now"}
        </Button>
        {children}
      </div>
    </>
  );
}

function Content({ open, home }: { open: OpenDrop; home: string }) {
  const { dropped, reading } = open.entry;
  const navigate = useNavigate();
  const remove = useDeleteDrop();
  const isReading = useReading(dropped.id)?.status === "pending" || reading;
  const view = isReading ? "reading" : dropped.state === "unread" ? "unread" : "review";
  useEffect(() => {
    // What had the keyboard is gone with the last view.
    if (document.activeElement === document.body) document.getElementById("main")?.focus();
  }, [view]);
  const deleteIt = (
    <SureButton
      sure="Delete it now"
      busy={remove.isPending}
      onConfirm={() => {
        const isStill = markPage();
        remove.mutate(dropped, { onSuccess: () => void (isStill() && navigate(home, { replace: true })) });
      }}
    >
      Delete
    </SureButton>
  );
  if (view === "reading") return <Reading dropped={dropped} />;
  if (open.review.proposals.length > 0) return <ReviewDrop open={open} home={home} deleteIt={deleteIt} />;
  if (view === "unread" || dropped.kind !== "alignment") {
    return (
      <Unread dropped={dropped} home={home}>
        {deleteIt}
      </Unread>
    );
  }
  return (
    <>
      <PageHeader title={dropped.name} />
      <Notes notes={dropped.notes} />
      <div className="flex flex-wrap gap-2">
        <LinkButton to={home}>Back to the Inbox</LinkButton>
        {deleteIt}
      </div>
    </>
  );
}

/** One drop: while it is read, when that failed, and its proposals. */
export function DropScreen({ drop, home }: { drop: string; home: string }) {
  const found = useInboxDrop(drop);
  const setOpen = useInboxStore((s) => s.setOpen);
  useEffect(() => {
    setOpen(drop);
    return () => setOpen(null);
  }, [drop, setOpen]);
  if (found.data) {
    return (
      <>
        <OldData title="Could not load it again" query={found} />
        <Content open={found.data} home={home} />
      </>
    );
  }
  if (!found.isError) return <LoadingState as="split" label="Loading the proposals" rows={8} />;
  return (
    <>
      <ErrorState title="Could not load it" error={found.error} onRetry={() => void found.refetch()} />
      <Link className="lk self-start" to={home}>
        Back to the Inbox
      </Link>
    </>
  );
}
