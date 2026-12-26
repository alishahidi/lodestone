import { useEffect, useRef, useState, type ReactNode } from "react";
import type { Task, TaskDetail } from "@/bindings";
import { Drawer } from "@/components/Dialog";
import { CopyButton } from "@/components/CopyButton";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Linked, MarkdownLine } from "@/components/Markdown";
import { StatusDot, StatusLabel } from "@/components/Status";
import { OpenIn } from "@/components/OpenIn";
import { Tabs } from "@/components/Tabs";
import { formatEstimate, formatTokens } from "@/lib/format";
import { hasFolder, hasSession, isActive, isAnswer, isOver, isResearch, isReviewed, needsPerson } from "@/lib/tasks";
import { useGoesBack, useProject, useTask, useWorkNow } from "@/queries/hooks";
import { useTaskRuns } from "@/stores/tasks";
import { Asks } from "./Asks";
import { ByHand } from "./ByHand";
import { CancelTask } from "./CancelTask";
import { Changes } from "./Changes";
import { CheckpointsInHistory } from "./Checkpoints";
import { Decide, InFolder } from "./Decide";
import { EditDialog, edits, type Edit } from "./EditTask";
import { History } from "./History";
import { PacketView } from "./PacketView";
import { PauseTask } from "./PauseTask";
import { RollBackSteps } from "./RollBackSteps";
import { Result } from "./Result";
import { RunLog } from "./RunLog";
import { Say } from "./Say";
import { Verifier } from "./Verifier";
import { lastShown, lastWork } from "./runs";

/** Each criterion, and what the reviewer said about it in the latest attempt. */
function Criteria({ task, detail }: { task: Task; detail: TaskDetail | undefined }) {
  // What was found about work that is thrown away says nothing about the next try.
  const fresh = task.status === "ready" || task.status === "todo";
  const reviews = fresh ? [] : (lastWork(detail?.runs ?? [])?.report?.criteria ?? []);
  return (
    <div className="min-w-0">
      <h3 className="text-xs text-fg3">Acceptance criteria</h3>
      <ul>
        {task.acceptance_criteria.map((criterion, i) => {
          const review = reviews.find((r) => r.number === i + 1);
          return (
            <li key={i} className="flex min-w-0 gap-2 py-0.5">
              <StatusDot status={review ? (review.met ? "done" : "failed") : "todo"}>
                {review ? (review.met ? "met" : "not met") : "not looked at yet"}
              </StatusDot>
              <span className="min-w-0 [overflow-wrap:anywhere]">
                <MarkdownLine text={criterion} />
              </span>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

function Fact({ name, children }: { name: string; children: ReactNode }) {
  return (
    <>
      <dt className="text-fg3">{name}</dt>
      <dd className="min-w-0 [overflow-wrap:anywhere]">{children}</dd>
    </>
  );
}

/** Where the work of a task is. */
function placeOf(task: Task): string {
  if (task.status === "done") return task.commit_sha ? "came into your folder" : "nothing was changed";
  if (task.status === "skipped") return "not in your folder";
  return "comes into your folder after its checks";
}

function Facts({ task, all, detail }: { task: Task; all: Task[]; detail: TaskDetail | undefined }) {
  // Also those of other projects, when it is a part of a workspace task.
  const needs = [...all.filter((t) => task.depends_on.includes(t.id)), ...(detail?.needs_elsewhere ?? [])];
  const blocks = [...all.filter((t) => t.depends_on.includes(task.id)), ...(detail?.blocks_elsewhere ?? [])];
  const word = (t: Pick<Task, "key" | "status">) => (t.status === "done" ? `${t.key}, done` : t.key);
  const research = isResearch(task);
  return (
    <dl className="grid grid-cols-[64px_minmax(0,1fr)] content-start gap-x-2 gap-y-1">
      <Fact name="Scope">{research ? "changes no files" : task.scope_paths.map((p) => (p === "**" ? "all files" : p)).join(", ") || "none"}</Fact>
      <Fact name="Needs">{needs.map(word).join("; ") || "nothing"}</Fact>
      <Fact name="Blocks">{blocks.map((t) => t.key).join(", ") || "nothing"}</Fact>
      <Fact name="Tokens">
        {detail && formatTokens(detail.tokens)}
        {task.token_estimate > 0 && ` of about ${formatEstimate(task.token_estimate)}`}
        {detail?.over_estimate && <span className="text-blocked">, far over its estimate</span>}
      </Fact>
      {!research && (
        <>
          <Fact name="Branch">
            {detail && !detail.branch && "the one that is checked out when it begins"}
            {detail?.branch && (
              <span className="flex min-w-0 items-center gap-2">
                <span className="min-w-0 truncate" title={detail.branch}>{detail.branch}</span> <CopyButton iconOnly text={detail.branch} what="the branch" />
              </span>
            )}
          </Fact>
          <Fact name="Work">{placeOf(task)}</Fact>
        </>
      )}
    </dl>
  );
}

/** "M, attempt 2 of 3". */
function Attempt({ task, detail }: { task: Task; detail: TaskDetail | undefined }) {
  const run = useTaskRuns((s) => s.runs[task.id]);
  const now = isActive(task) ? (run?.attempt ?? task.attempts + 1) : task.attempts + (task.status === "paused" ? 1 : 0);
  const parts = [task.size.toUpperCase(), now > 0 && `attempt ${now}${detail ? ` of ${detail.max_attempts}` : ""}`];
  return <span dir="auto" className="truncate text-xs text-fg2">{parts.filter(Boolean).join(", ")}</span>;
}

/** The way back for a task whose session went in circles. The reason above it says what happened, and the footer tries it again. */
function CirclesOffer({ task }: { task: Task }) {
  const project = useProject(task.project_id);
  const work = useWorkNow(project.data?.workspace_id ?? "");
  const circles = work.data?.needs_you.find((i) => i.task.id === task.id)?.circles;
  return circles ? (
    <div className="flex flex-wrap items-center gap-2">
      <RollBackSteps task={task} circles={circles} />
    </div>
  ) : null;
}

/** One task: what it is, how it goes, what it changed, and what the user can decide about it. */
export function TaskDrawer({ task, all, onClose }: { task: Task; all: Task[]; onClose: () => void }) {
  const detail = useTask(task.id);
  const [chosenTab, setTab] = useState<string | null>(null);
  // Who asked a question wants the answer, as soon as it is there.
  const tab = chosenTab ?? (isAnswer(task) && task.status === "done" ? "diff" : "log");
  /** The run whose log is shown. The newest one, until the user chooses. */
  const [chosen, setChosen] = useState<string | null>(null);
  /** The run whose packet is shown. The newest work, until the user chooses. */
  const [packetOf, setPacketOf] = useState<string | null>(null);
  const runs = detail.data?.runs ?? [];
  const cancelling = detail.data?.cancelling ?? false;
  const research = isResearch(task);
  const ends = useGoesBack(task.id) || cancelling;
  const [editing, setEditing] = useState<Edit | null>(null);
  const body = useRef<HTMLDivElement>(null);
  /** The button that opened another tab went away with its own, so the keyboard goes on from the tab that opened. */
  const fromHistory = useRef(false);
  useEffect(() => {
    if (fromHistory.current) body.current?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')?.focus();
    fromHistory.current = false;
  }, [tab]);

  function openFromHistory(to: "log" | "packet") {
    fromHistory.current = true;
    setTab(to);
  }

  /** A tab that the user opens shows the newest run. */
  function openTab(to: string) {
    setChosen(null);
    setPacketOf(null);
    setTab(to);
  }

  function panel() {
    if (detail.isError && !detail.data) {
      return <ErrorState title="Could not load this task" error={detail.error} onRetry={() => detail.refetch()} />;
    }
    if (!detail.data) return <LoadingState as="list" label="Loading the task" rows={6} />;
    if (tab === "log") {
      const unread = detail.data.messages.filter((m) => !m.heard_at);
      return (
        <>
          <RunLog task={task} run={runs.find((r) => r.id === chosen) ?? lastShown(runs)} />
          {hasSession(task) && <Say task={task} unread={unread} cancelling={cancelling} className="mt-2 border-t-0 px-0" />}
        </>
      );
    }
    if (tab === "packet") return <PacketView task={task} runs={runs} chosen={packetOf} />;
    if (tab === "diff") return research ? <Result task={task} found={detail.data.found ?? null} /> : <Changes task={task} />;
    if (tab === "verifier") return <Verifier task={task} runs={runs} />;
    return (
      <>
        <History
          runs={runs}
          onShowLog={(id) => {
            setChosen(id);
            openFromHistory("log");
          }}
          onShowPacket={(id) => {
            setPacketOf(id);
            openFromHistory("packet");
          }}
        />
        {!research && <CheckpointsInHistory task={task} />}
      </>
    );
  }

  const places = (
    <>
      <ByHand key={task.id} task={task} />
      {hasFolder(task) && <OpenIn of={{ kind: "task", id: task.id }} name={task.key} />}
    </>
  );
  const tabs = { log: "Live log", packet: "Context packet", diff: research ? "Result" : "Diff", verifier: "Verifier", history: "History" };
  return (
    <Drawer
      open
      onOpenChange={(open) => !open && onClose()}
      title={task.title.replaceAll("`", "")}
      description={`Task ${task.key}`}
      above={
        <>
          <b className="shrink-0">{task.key}</b>
          <CopyButton iconOnly text={task.key} what="the key" />
          <StatusLabel status={task.status} />
          <Attempt task={task} detail={detail.data} />
        </>
      }
      footer={isOver(task) ? (task.commit_sha && !research ? <InFolder task={task} /> : undefined) : (
          <>
            {hasSession(task) && <PauseTask task={task} pausing={detail.data?.pausing ?? false} ends={ends} />}
            {task.status === "with_you" ? places : <Decide task={task} isMain more={edits(task, setEditing)}>{places}</Decide>}
            {editing && <EditDialog task={task} about={editing} onClose={() => setEditing(null)} onGone={onClose} />}
            {hasSession(task) && <CancelTask task={task} cancelling={cancelling} ends={ends} />}
          </>
        )}
    >
      <div ref={body} className="flex min-w-0 flex-col gap-4">
        <Asks asks={detail.data?.asks ?? []} announce />
        {task.status_reason && (
          <p className={needsPerson(task) ? "whitespace-pre-wrap text-human [overflow-wrap:anywhere]" : "whitespace-pre-wrap text-fg2 [overflow-wrap:anywhere]"}>
            <Linked text={task.status_reason} />
          </p>
        )}
        {task.status === "needs_human" && <CirclesOffer task={task} />}
        {task.description && (
          <p className="whitespace-pre-wrap text-fg2 [overflow-wrap:anywhere]">
            <MarkdownLine links text={task.description} />
          </p>
        )}
        <div className="grid gap-6 min-[900px]:grid-cols-[minmax(0,1.2fr)_minmax(0,1fr)]">
          {/* Where nobody reviews the work, nothing would ever be said about them. */}
          {isReviewed(task) && <Criteria task={task} detail={detail.data} />}
          <Facts task={task} all={all} detail={detail.data} />
        </div>
        <Tabs
          label={task.key}
          value={tab}
          onValueChange={openTab}
          items={Object.entries(tabs).map(([value, label]) => ({ value, label, content: value === tab && panel() }))}
        />
      </div>
    </Drawer>
  );
}
