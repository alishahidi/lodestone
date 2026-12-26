import { useState } from "react";
import { Link, useParams } from "react-router";
import type { WorkItem, WorkNow } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState } from "@/components/Feedback";
import { MarkdownLine } from "@/components/Markdown";
import { PageHeader } from "@/components/PageHeader";
import { Segmented, type Segment } from "@/components/Segmented";
import { Section } from "@/components/Section";
import { StatusDot, StatusLabel } from "@/components/Status";
import { formatClock, formatTokens, plural } from "@/lib/format";
import { endedPanes, endOf, placePanes } from "@/lib/live";
import { isOver, taskPath } from "@/lib/tasks";
import { shortPath } from "@/lib/path";
import { waitingIn } from "@/lib/waiting";
import { useOpenWalks } from "@/queries/walks";
import { useOwnSessions } from "@/queries/byHand";
import { useHeldPanes, useHomeDir, useWorkNow } from "@/queries/hooks";
import { useDrafts } from "@/stores/drafts";
import { useEndedStore } from "@/stores/ended";
import { NeedsBand } from "../needs/NeedsBand";
import { ByHand } from "../project/task/ByHand";
import { Pane } from "./Pane";
import { Panes, type Layout } from "./Panes";

const layouts: Segment<Layout>[] = [
  { value: "side", label: "Side by side" },
  { value: "list", label: "List" },
];

/** Which tasks have a pane now, and in which order. Panes keep their places while Live is open. */
function usePanes(work: WorkNow, workspaceId: string) {
  const goingBack = useHeldPanes(workspaceId);
  const closedEnds = useEndedStore((s) => s.closed);
  const [seen] = useState(() => new Set(useEndedStore.getState().seen));
  const [shown, setShown] = useState<ReadonlySet<string>>(() => new Set());
  const [places, setPlaces] = useState<string[]>([]);

  const going = [...work.running, ...work.paused];
  const active = [...going, ...goingBack.filter((h) => !going.some((i) => i.task.id === h.task.id))];
  // Between two tasks nothing runs for a moment.
  const isQuiet = active.length === 0 && !work.ended.some((e) => e.next?.kind === "task");
  const ended = endedPanes({ ended: work.ended, closed: new Set(closedEnds), seen, shown, active: new Set(active.map((i) => i.task.id)), isQuiet });
  const order = placePanes(places, active, ended.map((e) => e.item));
  // What the next look at the work needs to know. React renders again at once, before anything is on the screen.
  if (order.length !== places.length) setPlaces(order);
  if (ended.some((e) => !shown.has(endOf(e)))) setShown(new Set([...shown, ...ended.map(endOf)]));

  const panes = order.flatMap((id) => {
    const over = ended.find((e) => e.item.task.id === id);
    const item = over?.item ?? active.find((i) => i.task.id === id);
    return item ? [{ item, over }] : [];
  });
  return { panes, ended, isQuiet };
}

function LiveContent({ work, workspaceId }: { work: WorkNow; workspaceId: string }) {
  const { panes, ended, isQuiet } = usePanes(work, workspaceId);
  const [layout, setLayout] = useState<Layout>("side");
  const close = (some: typeof ended) => {
    useEndedStore.getState().close(some.map(endOf));
    useDrafts.getState().forget(some.map((e) => e.item.task).filter(isOver).map((t) => t.id));
  };
  const { running, paused, asks } = work;
  // A question is answered in the pane of its task.
  const isInPane = (taskId: string) => panes.some(({ item }) => item.task.id === taskId);
  const walks = useOpenWalks(workspaceId).data;
  const waiting = waitingIn({ ...work, asks: asks.filter((a) => !isInPane(a.task_id)) }, walks);
  const projects = new Set(running.map((i) => i.task.project_id)).size;
  const runs = running.length > 0 ? `${plural(running.length, "task")} in ${plural(projects, "project")}` : "Nothing runs";
  const waits = paused.length > 0 && `${plural(paused.length, "task")} ${paused.length === 1 ? "is" : "are"} paused`;
  // One tree with and without panes: a dialog of the band stays open when the last task ends.
  return (
    <div className="flex h-full min-h-0 flex-col gap-4">
      <PageHeader title="Live" note={[runs, waits].filter(Boolean).join(", ")}>
        {ended.length > 1 && (
          <Button variant="quiet" onClick={() => close(ended)}>
            Close all that ended
          </Button>
        )}
        {panes.length > 0 && <Segmented options={layouts} value={layout} onChange={setLayout} label="Layout" />}
      </PageHeader>
      <NeedsBand waiting={waiting} isNamed />
      <WithYou items={work.with_you} />
      <OwnSessions />
      {isQuiet && panes.length > 0 && <h2 className="-mb-2 font-bold">Last tasks</h2>}
      {panes.length === 0 ? (
        <EmptyState
          text="Tasks show up here while Claude Code works on them. Start an approved plan to see one."
          action={
            <LinkButton variant="primary" to={`/w/${workspaceId}/projects`}>
              Open projects
            </LinkButton>
          }
        />
      ) : (
        <Panes layout={layout}>
          {panes.map(({ item, over }) => (
            <Pane
              key={item.task.id}
              item={item}
              asks={asks.filter((a) => a.task_id === item.task.id)}
              ended={over}
              onClose={over && (() => close([over]))}
            />
          ))}
        </Panes>
      )}
    </div>
  );
}

/** The tasks on which the user goes on by hand. Lodestone does nothing there until they give them back. */
function WithYou({ items }: { items: WorkItem[] }) {
  if (items.length === 0) return null;
  return (
    <section aria-label="With you" className="flex min-w-0 shrink-0 flex-col gap-2">
      {items.map(({ task, project }) => (
        <div key={task.id} className="band">
          <StatusLabel status={task.status} />
          <span className="min-w-40 flex-1 [overflow-wrap:anywhere]">
            <Link className="lk font-bold" to={taskPath(task)}>
              {task.key}
            </Link>{" "}
            <bdi>
              <MarkdownLine text={task.title} />
            </bdi>
            <span className="text-fg2"> in {project}</span>
          </span>
          <ByHand task={task} />
        </div>
      ))}
    </section>
  );
}

/** What the user started with `lodestone claude`, in any folder. Lodestone only looks. */
function OwnSessions() {
  const own = useOwnSessions().data ?? [];
  const home = useHomeDir();
  if (own.length === 0) return null;
  return (
    <Section title="Your own sessions" note="Their tokens are not in the budget">
      <ul>
        {own.map(({ id, folder, guarded, started_at, tokens }) => (
          <li key={id} className="li flex-wrap">
            <StatusDot status="with_you" />
            <span className="path min-w-40 flex-1 truncate" title={folder}>
              {shortPath(folder, home)}
            </span>
            <span className={guarded ? "text-fg2" : "text-human"}>{guarded ? "guard" : "no guard"}</span>
            <span className="text-fg2">since {formatClock(started_at).slice(0, 5)}</span>
            <span className="text-right">
              {tokens
                ? `${formatTokens(tokens.input + tokens.output + tokens.cache_write)} tokens, and ${formatTokens(tokens.cache_read)} from the cache`
                : "tokens not known"}
            </span>
          </li>
        ))}
      </ul>
    </Section>
  );
}

/** Every task that runs in the workspace, is paused, or ended and was not looked at yet, with what its session asks. */
export function LiveScreen() {
  const { ws: workspaceId = "" } = useParams();
  const work = useWorkNow(workspaceId);
  if (work.isError && !work.data) {
    return <ErrorState title="Could not load what runs" error={work.error} onRetry={() => work.refetch()} />;
  }
  if (!work.data) return <LoadingState page as="panes" label="Loading what runs" rows={8} />;
  // Another workspace is another Live: what was seen there before is asked anew.
  return <LiveContent key={workspaceId} work={work.data} workspaceId={workspaceId} />;
}
