import { useMemo, useState } from "react";
import { Link, useParams } from "react-router";
import type { Permission, Run, Task, WorkItem } from "@/bindings";
import { LinkButton } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState } from "@/components/Feedback";
import { LogStream } from "@/components/LogStream";
import { MarkdownLine } from "@/components/Markdown";
import { Tape } from "@/components/Meters";
import { PageHeader } from "@/components/PageHeader";
import { Segmented, type Segment } from "@/components/Segmented";
import { StatusLabel } from "@/components/Status";
import { cn } from "@/lib/cn";
import { formatTokens, formatUsd, plural } from "@/lib/format";
import { readable } from "@/lib/runLog";
import { tapeOf, tapeText } from "@/lib/tape";
import { taskPath } from "@/lib/tasks";
import { useRunLog, useWorkNow } from "@/queries/hooks";
import { useTaskRuns } from "@/stores/tasks";
import { Elapsed } from "../project/plan/Progress";
import { Asks } from "../project/task/Asks";
import { CancelTask } from "../project/task/CancelTask";
import { PauseTask } from "../project/task/PauseTask";
import { Say } from "../project/task/Say";
import { tokensOf } from "../project/task/runs";
import { runWord } from "../project/task/runWord";
import { useStepText } from "./WorkRows";

type Layout = "side" | "list";

const layouts: Segment<Layout>[] = [
  { value: "side", label: "Side by side" },
  { value: "list", label: "List" },
];

const quiet = (text: string) => <p className="flex-1 border-t border-line p-3 text-fg2">{text}</p>;

function Stream({ task, run }: { task: Task; run: Run }) {
  const live = run.exit_status === "running";
  const log = useRunLog(task.id, run.id, live);
  const lines = useMemo(() => readable(log.data?.lines ?? []), [log.data]);
  const ticks = tapeOf(log.data?.lines ?? [], live);
  if (log.isError && !log.data) return <ErrorState title="Could not read the log" error={log.error} onRetry={() => log.refetch()} />;
  return (
    <>
      <div className="px-3 pb-3">
        <Tape ticks={ticks} label={tapeText(ticks)} />
      </div>
      {lines.length > 0 ? (
        <LogStream lines={lines} label={`Log of ${task.key}`} style={{ flex: 1, borderTop: "1px solid var(--line)" }} />
      ) : (
        quiet(log.data ? "Claude Code has not said anything yet." : "Loading the log.")
      )}
    </>
  );
}

/** One task that runs or is paused: what it is, what it used, and its log. */
function Pane({ item: { task, project, run: newest, over_estimate, unread, pausing }, asks }: { item: WorkItem; asks: Permission[] }) {
  const latest = useTaskRuns((s) => s.runs[task.id]);
  // How it went before the pause is over.
  const progress = task.status === "paused" ? undefined : latest;
  const overview = newest?.kind === "summarize" && newest.exit_status === "running";
  // While a try is prepared, the newest run is one of the last try, or it looks at the files for this one.
  const run = progress?.step === "preparing" && !overview ? null : newest;
  return (
    <article className="pane flex min-h-0 min-w-0 flex-col overflow-x-hidden overflow-y-auto" tabIndex={-1} aria-label={`${task.key} live`}>
      <div className="flex min-w-0 flex-col gap-1 p-3">
        <div className="flex min-w-0 items-center gap-2">
          <Link className="lk shrink-0 font-bold" to={taskPath(task)}>
            {task.key}
          </Link>
          <span className="truncate text-fg2">{project}</span>
          <StatusLabel status={task.status} className="ml-auto shrink-0" />
        </div>
        <span className="truncate" title={task.title}>
          <MarkdownLine text={task.title} />
        </span>
        <div className="flex min-w-0 gap-2 text-xs text-fg2">
          {run && (
            <>
              {overview && <span className="shrink-0">{runWord(run).toLowerCase()}</span>}
              <span>{run.model}</span>
              <span>{formatTokens(tokensOf(run))} tokens</span>
              {run.usage.cost_usd ? <span>{formatUsd(run.usage.cost_usd)}</span> : null}
            </>
          )}
          <span className="ml-auto truncate">{useStepText(task)}</span>
        </div>
        {over_estimate && <span className="text-xs text-blocked">Far over its estimate</span>}
        <Elapsed run={progress} className="truncate text-xs text-fg3" />
        <div className="-mx-2 flex min-w-0 items-center gap-2">
          <PauseTask task={task} pausing={pausing} />
          <CancelTask task={task} />
        </div>
      </div>
      {run ? <Stream key={run.id} task={task} run={run} /> : quiet("The project is checked as it is, before Claude Code starts.")}
      <Asks asks={asks} />
      <Say task={task} unread={unread} />
    </article>
  );
}

/** Every task that runs in the workspace or is paused, side by side, with what its session asks the user. */
export function LiveScreen() {
  const { ws: workspaceId = "" } = useParams();
  const work = useWorkNow(workspaceId);
  const [layout, setLayout] = useState<Layout>("side");
  if (work.isError && !work.data) {
    return <ErrorState title="Could not load what runs" error={work.error} onRetry={() => work.refetch()} />;
  }
  if (!work.data) return <LoadingState label="Loading what runs" rows={8} />;
  const { running, paused, asks } = work.data;
  // Always in the same places: a pane must not go away from the mouse when its task pauses.
  const place = (a: WorkItem, b: WorkItem) => a.project.localeCompare(b.project) || a.task.order - b.task.order;
  const shown = [...running, ...paused].sort(place);
  if (shown.length === 0) {
    return (
      <>
        <PageHeader title="Live" note="Nothing runs" />
        <EmptyState
          text="Tasks show up here while Claude Code works on them. Start an approved plan to see one."
          action={
            <LinkButton variant="primary" to={`/w/${workspaceId}/projects`}>
              Open projects
            </LinkButton>
          }
        />
      </>
    );
  }
  const projects = new Set(running.map((i) => i.task.project_id)).size;
  const runs = running.length > 0 ? `${plural(running.length, "task")} in ${plural(projects, "project")}` : "Nothing runs";
  const waits = paused.length > 0 && `${plural(paused.length, "task")} ${paused.length === 1 ? "is" : "are"} paused`;
  return (
    <div className="flex h-full min-h-0 flex-col gap-4">
      <PageHeader title="Live" note={[runs, waits].filter(Boolean).join(", ")}>
        <Segmented options={layouts} value={layout} onChange={setLayout} label="Layout" />
      </PageHeader>
      <div
        className={cn(
          "scroll grid min-h-0 flex-1 gap-4",
          layout === "side" ? "auto-cols-[minmax(280px,1fr)] grid-flow-col grid-rows-[minmax(320px,1fr)]" : "auto-rows-[440px]",
        )}
      >
        {shown.map((item) => (
          <Pane key={item.task.id} item={item} asks={asks.filter((a) => a.task_id === item.task.id)} />
        ))}
      </div>
    </div>
  );
}
