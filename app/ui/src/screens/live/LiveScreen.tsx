import { useState } from "react";
import { useParams } from "react-router";
import type { WorkItem } from "@/bindings";
import { LinkButton } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState } from "@/components/Feedback";
import { PageHeader } from "@/components/PageHeader";
import { Segmented, type Segment } from "@/components/Segmented";
import { cn } from "@/lib/cn";
import { plural } from "@/lib/format";
import { useWorkNow } from "@/queries/hooks";
import { CirclesBand } from "./CirclesBand";
import { Pane } from "./Pane";

type Layout = "side" | "list";

const layouts: Segment<Layout>[] = [
  { value: "side", label: "Side by side" },
  { value: "list", label: "List" },
];

/** Every task that runs in the workspace or is paused, side by side, with what its session asks the user. */
export function LiveScreen() {
  const { ws: workspaceId = "" } = useParams();
  const work = useWorkNow(workspaceId);
  const [layout, setLayout] = useState<Layout>("side");
  if (work.isError && !work.data) {
    return <ErrorState title="Could not load what runs" error={work.error} onRetry={() => work.refetch()} />;
  }
  if (!work.data) return <LoadingState label="Loading what runs" rows={8} />;
  const { running, paused, asks, needs_you } = work.data;
  // Always in the same places: a pane must not go away from the mouse when its task pauses.
  const place = (a: WorkItem, b: WorkItem) => a.project.localeCompare(b.project) || a.task.order - b.task.order;
  const shown = [...running, ...paused].sort(place);
  if (shown.length === 0) {
    return (
      <>
        <PageHeader title="Live" note="Nothing runs" />
        <CirclesBand items={needs_you} />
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
      <CirclesBand items={needs_you} />
      <div
        className={cn(
          // Below the height of a pane the whole screen scrolls.
          "scroll grid min-h-80 flex-1 gap-4",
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
