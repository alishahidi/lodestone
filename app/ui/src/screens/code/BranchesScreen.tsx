import { useState } from "react";
import { useSearchParams } from "react-router";
import type { BranchRow, Project } from "@/bindings";
import { Button } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState } from "@/components/Feedback";
import { Input } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { Panes } from "@/components/Panes";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { formatRelative, plural } from "@/lib/format";
import { useBranchList, useNews } from "@/queries/branches";
import { useHistory } from "@/queries/code";
import { useGitNow } from "@/queries/git";
import { MergeDialog } from "../project/git/MergeDialog";
import { useTrustFirst } from "../project/plan/useTrustFirst";
import { BranchDetails } from "./BranchDetails";
import { NewBranch } from "./BranchDialogs";
import { History } from "./History";

const isWork = (r: BranchRow) => r.is_ours || r.tasks.length > 0;

function Row({ row, isOn, hasRemote, onChoose, onPull }: { row: BranchRow; isOn: boolean; hasRemote: boolean; onChoose: () => void; onPull: (from: string) => void }) {
  const [isOver, setOver] = useState(false);
  const notes = [
    row.is_current && "you are here",
    formatRelative(row.changed_at),
    hasRemote && !row.is_remote && (row.unpushed == null ? "not pushed" : row.unpushed > 0 && `${row.unpushed} not pushed`),
    Boolean(row.incoming) && `${row.incoming} new there`,
  ].filter(Boolean);
  return (
    <li aria-label={row.name}>
      <button
        type="button"
        aria-pressed={isOn}
        title={row.name}
        draggable
        className={cn("branchrow", isOn && "on", isOver && "over")}
        onClick={onChoose}
        onDragStart={(e) => (e.dataTransfer.setData("text/x-branch", row.name), (e.dataTransfer.effectAllowed = "link"))}
        onDragOver={(e) => e.dataTransfer.types.includes("text/x-branch") && (e.preventDefault(), setOver(true))}
        onDragLeave={() => setOver(false)}
        onDrop={(e) => {
          e.preventDefault();
          setOver(false);
          const from = e.dataTransfer.getData("text/x-branch");
          if (from && from !== row.name) onPull(from);
        }}
      >
        <Icon name={row.is_current ? "check" : "git"} className={row.is_current ? "text-done" : "text-fg2"} />
        <span className="min-w-0 flex-1">
          <span dir="ltr" className="block truncate">{row.name}</span>
          <span className="block truncate text-xs text-fg2">{notes.join(" · ")}</span>
        </span>
        <span className="shrink-0 text-xs text-fg2">
          {row.ahead ? <span title={`${plural(row.ahead, "commit")} that ${row.base} does not have`}>{`↑${row.ahead} `}</span> : null}
          {row.behind ? <span title={`${plural(row.behind, "commit")} of ${row.base} that it does not have`}>{`↓${row.behind}`}</span> : null}
        </span>
      </button>
    </li>
  );
}

/** Every branch of the project: how they go together, how each one stands, and what can be done with it. */
export function BranchesScreen({ project }: { project: Project }) {
  const { id } = project;
  const list = useBranchList(id);
  const history = useHistory(id);
  const now = useGitNow(id).data;
  const news = useNews(id);
  const { withTrust, dialog } = useTrustFirst(project);
  const [params, setParams] = useSearchParams();
  const [find, setFind] = useState("");
  const [isOpen, setOpen] = useState(params.has("at"));
  const [newFrom, setNewFrom] = useState<string | null>(null);
  const [merge, setMerge] = useState<{ from?: string; into?: string } | null>(null);
  if (list.isError && !list.data) return <div className="p-6"><ErrorState title="Could not read the branches" error={list.error} onRetry={() => void list.refetch()} /></div>;
  if (!list.data) return <div className="p-6"><LoadingState as="split" label="Reading the branches" rows={5} /></div>;
  const all = list.data;
  const row = all.find((r) => r.name === params.get("at")) ?? all.find((r) => r.is_current) ?? all[0];
  const choose = (at: string) => (setParams({ at }, { replace: true }), setOpen(true));
  const words = find.trim().toLowerCase();
  const shown = all.filter((r) => r.name.toLowerCase().includes(words));
  const group = (title: string, rows: BranchRow[], empty?: string) =>
    (rows.length > 0 || (empty && !words)) && (
      <section aria-label={title}>
        <h2 className="px-3 pt-3 pb-1 text-xs text-fg2">{title}</h2>
        {rows.length === 0 && <p className="px-3 py-1 text-fg2">{empty}</p>}
        <ul>
          {rows.map((r) => <Row key={r.name} row={r} isOn={r.name === row?.name} hasRemote={Boolean(now?.remote)} onChoose={() => choose(r.name)} onPull={(from) => setMerge({ from, into: r.name })} />)}
        </ul>
      </section>
    );
  const local = shown.filter((r) => !r.is_remote);
  const left = (
    <>
      <div className="shrink-0 p-3 pb-0"><Input type="search" aria-label="Find a branch" placeholder="Find a branch" value={find} onChange={(e) => setFind(e.target.value)} /></div>
      <div className="scroll flex-1 pb-3">
        {shown.length === 0 && <p className="p-3 text-fg2">{words ? "No branch has this name." : "There is no branch yet."}</p>}
        {group("Yours", local.filter((r) => !isWork(r) && !r.is_shared))}
        {group("Work of Lodestone", local.filter((r) => isWork(r) && !r.is_shared), "No work yet. The branch of each request shows here.")}
        {group("Shared", local.filter((r) => r.is_shared))}
        {group(`Only on ${now?.remote ?? "the remote"}`, shown.filter((r) => r.is_remote))}
      </div>
    </>
  );
  const main = (
    <div className="scroll flex-1" tabIndex={0} role="region" aria-label="How the branches go together">
      {history.isError && !history.data ? <div className="p-4"><ErrorState title="Could not read the commits" error={history.error} onRetry={() => void history.refetch()} /></div> : !history.data ? <div className="p-4"><LoadingState label="Reading the commits" rows={8} /></div> : history.data.length === 0 ? <div className="p-4"><EmptyState text="There is no commit yet." /></div> : (
        <History rows={history.data} at={row?.name ?? null} onChoose={choose} isKnown={(b) => all.some((r) => r.name === b)} />
      )}
    </div>
  );
  return (
    <div className="place">
      <div className="placehead">
        <h1 className="font-bold">Branches</h1>
        <span dir="auto" className="min-w-0 truncate text-fg2">{project.name}</span>
        <span className="ml-auto flex min-w-0 flex-wrap items-center justify-end gap-2">
          {now?.remote && <Button busy={news.isPending} title={`Asks ${now.remote} what is new. Your files and branches stay as they are.`} onClick={() => withTrust(() => news.mutate())}><Icon name="refresh" />Look for news</Button>}
          <Button onClick={() => setMerge({})}>Merge branches</Button>
          <Button onClick={() => setNewFrom("")}><Icon name="plus" />New branch</Button>
        </span>
      </div>
      {news.isError && <p role="alert" className="shrink-0 border-b border-line px-4 py-2 text-failed wrap-anywhere">{errorMessage(news.error)}</p>}
      <Panes
        name="branches"
        left={left}
        leftLabel="Branches"
        main={main}
        mainLabel="Commits"
        isMainOpen={false}
        onBack={() => undefined}
        right={row && <BranchDetails key={row.name} project={project} row={row} now={now} onNew={() => setNewFrom(row.name)} onMerge={(from, into) => setMerge({ from, into })} onChoose={choose} />}
        rightLabel={row ? `About ${row.name}` : "Details"}
        isRightOpen={isOpen}
        onCloseRight={() => setOpen(false)}
      />
      {dialog}
      {merge && <MergeDialog project={project} start={merge} onClose={() => setMerge(null)} />}
      {newFrom !== null && <NewBranch project={project} from={newFrom || undefined} onClose={() => setNewFrom(null)} />}
    </div>
  );
}
