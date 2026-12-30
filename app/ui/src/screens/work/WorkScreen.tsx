import { useDeferredValue, useState, type ReactNode } from "react";
import { Link, useNavigate, useParams } from "react-router";
import { toast } from "sonner";
import type { BinnedWalk } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { Input } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { Segmented } from "@/components/Segmented";
import { StatusDot } from "@/components/Status";
import { SureButton } from "@/components/SureButton";
import { errorMessage } from "@/lib/errors";
import { formatWhen, plural } from "@/lib/format";
import { titleOf } from "@/lib/walks";
import { useProjects } from "@/queries/hooks";
import { useBinned, useBinWalk, useDeleteWalk, usePutBackWalk } from "@/queries/walks";
import { BIN_DAYS, useBin, type BinnedDraft } from "@/stores/bin";
import { homeKey } from "@/stores/box";
import { talkKey } from "../talk/TalkBox";
import { foundIn, hasWords, useBoxes, useMyWork, type Work } from "./useMyWork";

const views = { all: "All", needs: "Needs you", working: "Working", done: "Done", draft: "Not sent", bin: "Bin" } as const;
type View = keyof typeof views;

/** So many rows are shown at once. A click shows more of them. */
const STEP = 100;

const nothing: Record<View, string> = {
  all: "Everything that you ask for is found here, also when it is done.",
  needs: "Nothing waits for you.",
  working: "Nothing works now.",
  done: "Nothing is done yet.",
  draft: "Every word that you typed was sent.",
  bin: `The bin is empty. A talk that you throw away stays here for ${BIN_DAYS} days.`,
};

function Line({ dot, title, about, right, to, act }: { dot: ReactNode; title: string; about: string; right: ReactNode; to?: string; act?: ReactNode }) {
  const inside = (
    <>
      <span className="grid w-4 shrink-0 place-items-center">{dot}</span>
      <span className="min-w-0 flex-1">
        <span dir="auto" className="block truncate" title={title}>{title}</span>
        <span dir="auto" className="block truncate text-xs text-fg2" title={about}>{about}</span>
      </span>
      <span className="shrink-0 text-xs text-fg2">{right}</span>
    </>
  );
  return (
    <li className="flex min-w-0 items-center border-b border-line pr-2">
      {to ? <Link to={to} state={{ write: true }} className="rowbtn flex min-h-12 min-w-0 flex-1 items-center gap-3 border-0! px-4">{inside}</Link> : <div className="flex min-h-12 min-w-0 flex-1 items-center gap-3 px-4">{inside}</div>}
      {act}
    </li>
  );
}

const timeOf = (at: number) => <time dateTime={new Date(at).toISOString()} title={new Date(at).toLocaleString()}>{formatWhen(at)}</time>;

function Row({ work, typed, act }: { work: Work; typed: string; act?: ReactNode }) {
  const found = typed ? foundIn(work, typed) : null;
  return (
    <Line
      dot={work.status ? <StatusDot status={work.status}>{work.word}</StatusDot> : <Icon name={work.kind === "Document" ? "file" : "edit"} />}
      title={work.title}
      about={[work.kind, work.place, found].filter(Boolean).join(" · ")}
      right={work.at && (work.stand === "done" || work.stand === "text") ? timeOf(work.at) : work.word}
      to={work.to}
      act={act}
    />
  );
}

/** What was thrown away, with the way back. */
function Binned({ workspaceId, typed }: { workspaceId: string; typed: string }) {
  const binned = useBinned(workspaceId);
  const putBack = usePutBackWalk();
  const remove = useDeleteWalk();
  const { drafts, putIn, takeOut, forget } = useBin();
  const boxes = useBoxes(workspaceId);
  const back = (d: BinnedDraft) => {
    // Its box can be gone, or stand in another workspace. Then the words come to the first page here, where they are seen.
    const isHere = boxes.some((b) => b.key === d.key);
    takeOut(d.id, isHere ? undefined : homeKey(workspaceId));
    if (!isHere) toast("Its place is not here any more. The words stand in the box of the first page.");
  };
  const projects = useProjects(workspaceId).data;
  if (binned.isError && !binned.data) return <div className="p-4"><ErrorState title="Could not load the bin" error={binned.error} onRetry={() => void binned.refetch()} /></div>;
  if (!binned.data) return <div className="p-4"><LoadingState as="list" label="Loading the bin" rows={4} /></div>;
  const has = (text: string) => text.toLowerCase().includes(typed.toLowerCase());
  const ofTalk = new Map<string, BinnedWalk[]>();
  for (const b of binned.data) ofTalk.set(b.view.walk.thread ?? b.view.walk.id, [...(ofTalk.get(b.view.walk.thread ?? b.view.walk.id) ?? []), b]);
  const talks = [...ofTalk.values()].flatMap((all) => (all[0] && all.some((b) => has(b.view.walk.request)) ? [{ first: all[0], count: all.length }] : []));
  // The bin of the words is one for all workspaces.
  const words = drafts.filter((d) => has(d.text));
  if (talks.length + words.length === 0) return <div className="p-4"><EmptyState text={typed ? `Nothing in the bin has "${typed}".` : nothing.bin} /></div>;
  const error = putBack.error ?? remove.error;
  return (
    <>
      <p className="px-4 py-2 text-fg2">{`After ${BIN_DAYS} days it is gone. What a talk did stays, also in git.`}</p>
      {error && <p role="alert" className="px-4 pb-2 text-failed wrap-anywhere">{errorMessage(error)}</p>}
      <ul aria-label="Bin">
        {words.map((d) => (
          <Line key={d.id} dot={<Icon name="edit" />} title={titleOf(d.text)} about={`Not sent · ${d.name}`} right={timeOf(d.at)} act={
            <span className="flex shrink-0 gap-1">
              <Button aria-label={`Put back ${titleOf(d.text)}`} onClick={() => back(d)}>Put back</Button>
              <SureButton sure="Delete it now" label={`Delete ${titleOf(d.text)}`} onConfirm={() => forget(d.id)}>Delete</SureButton>
            </span>
          } />
        ))}
        {talks.map(({ first: { view: { walk }, binned_at }, count }) => {
          const title = titleOf(walk.request);
          return (
            <Line key={walk.id} dot={<Icon name="note" />} title={title} about={["Talk", plural(count, "message"), projects?.find((p) => p.project.id === walk.project_id)?.project.name].filter(Boolean).join(" · ")} right={timeOf(binned_at)} act={
              <span className="flex shrink-0 gap-1">
                <Button aria-label={`Put back ${title}`} busy={putBack.isPending && putBack.variables === walk.id} onClick={() => putBack.mutate(walk.id)}>Put back</Button>
                <SureButton sure="Delete it now" label={`Delete ${title}`} busy={remove.isPending && remove.variables === walk.id} onConfirm={() => remove.mutate(walk.id, { onSuccess: () => void putIn(talkKey(walk.thread ?? walk.id), title) })}>Delete</SureButton>
              </span>
            } />
          );
        })}
      </ul>
    </>
  );
}

function List({ workspaceId, view, typed }: { workspaceId: string; view: Exclude<View, "bin">; typed: string }) {
  const { items, isReading, failed, old } = useMyWork(workspaceId);
  const [most, setMost] = useState(STEP);
  const bin = useBinWalk();
  const putIn = useBin((s) => s.putIn);
  const takeOut = useBin((s) => s.takeOut);
  const navigate = useNavigate();
  const found = items.filter((w) => (view === "all" || w.stand === view) && (typed === "" || hasWords(w, typed)));
  const throwAway = (w: Work) => {
    // What had the keyboard goes with its row.
    document.getElementById("main")?.focus();
    if (w.draft) {
      const id = putIn(w.draft, w.place);
      toast("Put into the bin.", id ? { action: { label: "Undo", onClick: () => takeOut(id) } } : undefined);
    } else bin.mutate(w.id.replace("talk ", ""));
  };
  return (
    <>
      {failed && <div className="p-4"><ErrorState title="Some of your work could not be loaded" error={failed.error} onRetry={() => void failed.refetch()} /></div>}
      {old && <div className="p-4"><OldData title="Some of it could not be loaded again" query={old} /></div>}
      {isReading && found.length === 0 ? (
        <div className="p-4"><LoadingState as="list" label="Loading your work" rows={8} /></div>
      ) : found.length === 0 && !failed ? (
        <div className="p-4"><EmptyState text={typed ? `Nothing has "${typed}".` : nothing[view]} action={typed || view !== "all" ? undefined : <Button variant="primary" onClick={() => void navigate(`/w/${workspaceId}`, { state: { write: true } })}>Write the first one</Button>} /></div>
      ) : (
        <ul aria-label={views[view]}>
          {found.slice(0, most).map((w) => (
            <Row key={w.id} work={w} typed={typed} act={
              (w.draft || (w.kind === "Talk" && w.stand !== "working")) && (
                <Button variant="quiet" iconOnly aria-label={`Put into the bin: ${w.title}`} title={`Put into the bin. It stays there for ${BIN_DAYS} days.`} onClick={() => throwAway(w)}><Icon name="trash" /></Button>
              )
            } />
          ))}
        </ul>
      )}
      {found.length > most && <div className="p-4"><Button onClick={() => setMost(most + STEP)}>{`Show more, ${found.length - most} are left`}</Button></div>}
    </>
  );
}

/** Everything that the user ever asked for, wrote or made: talks, tasks, documents and words that were never sent. Nothing gets lost. */
export function WorkScreen() {
  const { ws: workspaceId = "" } = useParams();
  const [view, setView] = useState<View>("all");
  const [find, setFind] = useState("");
  const typed = useDeferredValue(find).trim();
  return (
    <div className="place">
      <div className="placehead">
        <h1 className="shrink-0 font-bold">All my work</h1>
        <span className="ml-auto flex min-w-0 flex-wrap items-center justify-end gap-2">
          <Input type="search" aria-label="Find in your work" placeholder="Find any word" className="w-48" value={find} onChange={(e) => setFind(e.target.value)} />
          <Segmented label="What is shown" value={view} onChange={setView} options={(Object.entries(views) as [View, string][]).map(([value, label]) => ({ value, label }))} />
          <LinkButton variant="primary" to={`/w/${workspaceId}`} state={{ write: true }}><Icon name="plus" />New</LinkButton>
        </span>
      </div>
      <div className="scroll flex-1">{view === "bin" ? <Binned workspaceId={workspaceId} typed={typed} /> : <List key={view} workspaceId={workspaceId} view={view} typed={typed} />}</div>
    </div>
  );
}
