import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import type { Project, WalkView } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { cn } from "@/lib/cn";
import { useDocs } from "@/queries/docs";
import { useMergeDraft } from "@/queries/git";
import { useTask } from "@/queries/hooks";
import { useWalkAction } from "@/queries/walks";
import { STAGE, useTalks } from "@/stores/talks";
import { Reader } from "../project/docs/Docs";
import { MergeToDecide } from "../project/git/MergeToDecide";
import { Plan } from "../project/Plan";
import { Changes } from "../project/task/Changes";
import { BranchMap } from "./BranchMap";
import type { Shown } from "./shown";

/** The border of the part beside the talk. The mouse and the arrow keys move it. */
function Grip() {
  const width = useTalks((s) => s.stageWidth);
  const setWidth = useTalks((s) => s.setStageWidth);
  const [moves, setMoves] = useState(false);
  const move = (e: PointerEvent<HTMLDivElement>) => {
    const all = e.currentTarget.parentElement?.parentElement?.getBoundingClientRect();
    if (moves && all) setWidth(((all.right - e.clientX) / all.width) * 100);
  };
  const keys = (e: KeyboardEvent) => {
    const step = { ArrowLeft: 2, ArrowRight: -2 }[e.key];
    if (!step) return;
    e.preventDefault();
    setWidth(width + step);
  };
  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label="Width of the part beside the talk"
      aria-valuemin={STAGE.least}
      aria-valuemax={STAGE.most}
      aria-valuenow={width}
      tabIndex={0}
      title="Pull to change the width. A double click takes the usual one."
      className={cn("grip", moves && "moves")}
      onPointerDown={(e) => (e.currentTarget.setPointerCapture(e.pointerId), setMoves(true))}
      onPointerMove={move}
      onPointerUp={() => setMoves(false)}
      onPointerCancel={() => setMoves(false)}
      onDoubleClick={() => setWidth(STAGE.usual)}
      onKeyDown={keys}
    />
  );
}

function ChangeOf({ taskId }: { taskId: string }) {
  const detail = useTask(taskId);
  if (detail.isError && !detail.data) return <ErrorState title="Could not load the change" error={detail.error} onRetry={() => void detail.refetch()} />;
  if (!detail.data) return <LoadingState label="Loading the change" rows={6} />;
  return <Changes task={detail.data.task} />;
}

function DocumentOf({ project, path }: { project: Project; path: string }) {
  const files = useDocs(project.id).data ?? [];
  return <Reader key={path} project={project} path={path} files={files} />;
}

function Conflict({ project, view: { walk }, onClose }: { project: Project; view: WalkView; onClose: () => void }) {
  const draft = useMergeDraft(project.id);
  const act = useWalkAction(walk.id, project.id);
  if (draft.isPending) return <LoadingState label="Loading the places" rows={6} />;
  if (!draft.data) return <p className="text-fg2">Every place is decided.</p>;
  return <MergeToDecide project={project} draft={draft.data} isGoing={act.isPending} onDecided={() => act.mutate("go on", { onSuccess: onClose })} />;
}

/** What the talk is about, beside it: the branches, the change, the plan or the document. In a narrow window it covers the talk. */
export function Stage({ project, shown, views, onClose }: { project: Project; shown: Shown; views: WalkView[]; onClose: () => void }) {
  const width = useTalks((s) => s.stageWidth);
  const box = useRef<HTMLElement>(null);
  const view = views.find((v) => v.walk.id === shown.walkId);
  // Whoever opened it with the keyboard goes on in it, where it covers the talk.
  useEffect(() => {
    if (window.matchMedia?.("(max-width: 1099px)").matches) box.current?.querySelector<HTMLElement>("[data-close]")?.focus();
  }, [shown.kind, shown.walkId]);
  if (!view) return null;
  const { walk } = view;
  const document = walk.steps.find((s) => s.document)?.document;
  const task = walk.steps.findLast((s) => s.kind === "change" && s.task_id)?.task_id;
  const own = `/p/${project.id}`;
  const parts = {
    branches: { title: walk.merge ? `${walk.merge.from} → ${walk.merge.into}` : "Branches", to: `${own}/branches`, word: "Open Branches", body: <BranchMap view={view} /> },
    conflict: { title: "Decide which lines stay", to: `${own}/branches`, word: "Open Branches", body: <Conflict project={project} view={view} onClose={onClose} /> },
    change: { title: "What it changed", to: `${own}/code`, word: "Open in Code", body: task ? <ChangeOf taskId={task} /> : null },
    document: { title: walk.steps.find((s) => s.document)?.words ?? "Document", to: `${own}/docs${document ? `?doc=${encodeURIComponent(document)}` : ""}`, word: "Open Documents", body: document ? <DocumentOf project={project} path={document} /> : null },
    plan: { title: "The plan", to: `${own}/plan`, word: "Open the plan", body: <Plan project={project} /> },
  };
  const { title, to, word, body } = parts[shown.kind];
  return (
    <section ref={box} className="stage" style={{ width: `${width}%` }} aria-label={title}>
      <Grip />
      <div className="stagehead">
        <h2 dir="auto" className="min-w-0 flex-1 truncate font-bold" title={title}>{title}</h2>
        <LinkButton to={to}>{word}</LinkButton>
        <Button variant="quiet" data-close onClick={onClose}><Icon name="x" />Close</Button>
      </div>
      <div className="stagebody" tabIndex={-1}><div className="appear min-w-0">{body}</div></div>
    </section>
  );
}
