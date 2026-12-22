import * as Tabs from "@radix-ui/react-tabs";
import {
  ArrowRightLeft,
  CheckCheck,
  Circle,
  Folder,
  GitCommit,
  Hammer,
  Layers,
  Play,
  Sparkles,
  Trash2,
  XCircle,
} from "lucide-react";
import { useState, type ReactNode } from "react";
import { useNavigate, useParams } from "react-router";
import { toast } from "sonner";
import type { Event, Project, TaskStatus } from "@/bindings";
import { Button } from "@/components/ui/Button";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { Textarea } from "@/components/ui/Field";
import { PageHeader } from "@/components/ui/PageHeader";
import { SegmentedBar } from "@/components/ui/SegmentedBar";
import { EmptyState, ErrorState, LoadingState, Skeleton } from "@/components/ui/States";
import { StatusBadge, statusLabel, statusTone, type Tone } from "@/components/ui/StatusBadge";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { formatRelative, formatTokens, formatUsd } from "@/lib/format";
import { useActivity, useDeleteProject, useProject, useProjects } from "@/queries/hooks";

/** Tabs of the project screen, in order. */
export const PROJECT_TABS = [
  { id: "overview", label: "Overview" },
  { id: "plan", label: "Plan" },
  { id: "roadmap", label: "Roadmap" },
  { id: "board", label: "Board" },
  { id: "graph", label: "Graph" },
  { id: "budget", label: "Budget" },
  { id: "skills", label: "Skills" },
  { id: "reports", label: "Reports" },
  { id: "settings", label: "Settings" },
] as const;

type Payload = Record<string, unknown>;

/** Icon, tone and readable text for one activity event. */
export function describeActivity(e: Event): { icon: ReactNode; tone: Tone; text: string; detail?: string } {
  const p = (e.payload && typeof e.payload === "object" && !Array.isArray(e.payload) ? e.payload : {}) as Payload;
  const title = typeof p.title === "string" ? p.title : undefined;
  const icon = (I: typeof Circle) => <I size={12} aria-hidden />;
  switch (e.kind) {
    case "project.created":
      return { icon: icon(Sparkles), tone: "muted", text: "Project created" };
    case "plan.approved":
      return { icon: icon(CheckCheck), tone: "done", text: "Plan approved" };
    case "task.status_changed": {
      const to = typeof p.to === "string" ? p.to : "";
      return {
        icon: icon(ArrowRightLeft),
        tone: to ? statusTone(to as TaskStatus, "task") : "muted",
        text: title ?? "Task updated",
        detail: to ? `→ ${statusLabel(to)}` : undefined,
      };
    }
    case "run.finished":
      return { icon: icon(Play), tone: p.outcome === "success" ? "done" : "failed", text: title ?? "Run finished", detail: "run finished" };
    case "verify.failed":
      return { icon: icon(XCircle), tone: "failed", text: title ?? "Verification failed", detail: "verifier failed" };
    case "commit.created":
      return { icon: icon(GitCommit), tone: "progress", text: "Commit", detail: typeof p.sha === "string" ? p.sha.slice(0, 7) : undefined };
    default:
      return { icon: icon(Circle), tone: "muted", text: statusLabel(e.kind.replace(".", " ")) };
  }
}

const toneText: Record<Tone, string> = {
  ready: "text-st-ready",
  progress: "text-st-progress",
  verifying: "text-st-verifying",
  done: "text-st-done",
  failed: "text-st-failed",
  human: "text-st-human",
  muted: "text-muted",
};

/** Recent activity for a project, as a timeline. */
function Activity({ projectId }: { projectId: string }) {
  const activity = useActivity(projectId, 20);
  if (activity.isPending) return <LoadingState rows={4} />;
  if (activity.isError) return <ErrorState error={activity.error} onRetry={() => activity.refetch()} />;
  if (!activity.data.length) return <EmptyState title="No activity yet" className="py-10" />;
  return (
    <ol className="card relative py-2">
      {activity.data.map((e, i) => {
        const d = describeActivity(e);
        return (
          <li key={e.id} className="relative flex items-start gap-3 px-4 py-2.5">
            {i < activity.data.length - 1 && (
              <span aria-hidden className="absolute top-[2.125rem] -bottom-[0.625rem] left-7 w-px -translate-x-1/2 bg-border" />
            )}
            <span className={cn("relative z-10 grid size-6 shrink-0 place-items-center rounded-full bg-surface-2 ring-1 ring-line-strong", toneText[d.tone])}>
              {d.icon}
            </span>
            <div className="min-w-0 flex-1 pt-0.5">
              <p className="truncate text-sm">{d.text}</p>
              {d.detail && <p className={cn("text-xs", toneText[d.tone])}>{d.detail}</p>}
            </div>
            <time className="shrink-0 pt-0.5 text-xs text-muted" dateTime={new Date(e.created_at).toISOString()}>
              {formatRelative(e.created_at)}
            </time>
          </li>
        );
      })}
    </ol>
  );
}

function Stat({ label, value, sub }: { label: string; value: ReactNode; sub?: ReactNode }) {
  return (
    <div className="card px-5 py-4">
      <div className="micro">{label}</div>
      <div className="mt-1.5 text-xl font-bold tabular-nums">{value}</div>
      {sub && <div className="mt-1 text-xs text-muted">{sub}</div>}
    </div>
  );
}

/** Headline numbers for a project, from its workspace's summaries. */
function ProjectStats({ project }: { project: Project }) {
  const projects = useProjects(project.workspace_id);
  const s = projects.data?.find((x) => x.project.id === project.id);
  if (!s) return <div className="grid grid-cols-4 gap-4">{[0, 1, 2, 3].map((i) => <Skeleton key={i} className="h-[5.5rem] rounded-[0.625rem]" />)}</div>;
  return (
    <div className="grid grid-cols-4 gap-4">
      <Stat
        label="Tasks"
        value={
          <>
            {s.tasks_done}
            <span className="text-muted">/{s.tasks_total}</span>
          </>
        }
        sub={<SegmentedBar done={s.tasks_done} total={s.tasks_total} label="Task progress" className="mt-2" />}
      />
      <Stat label="Tokens" value={formatTokens(s.weighted_tokens)} sub="weighted, cache reads × 0.1" />
      <Stat label="Cost" value={s.usage.cost_usd ? formatUsd(s.usage.cost_usd) : "$0"} sub="as reported by Claude Code" />
      <Stat label="Last activity" value={s.last_activity ? formatRelative(s.last_activity) : "—"} sub={`created ${formatRelative(project.created_at)}`} />
    </div>
  );
}

function Overview({ project }: { project: Project }) {
  return (
    <div className="space-y-8">
      <ProjectStats project={project} />
      <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,24rem)] gap-6">
        <section aria-labelledby="ask-h" className="card relative overflow-hidden p-6">
          <div
            aria-hidden
            className="pointer-events-none absolute -top-24 -right-24 size-64 rounded-full bg-[radial-gradient(closest-side,var(--ls-glow),transparent)]"
          />
          <div className="micro mb-2 flex items-center gap-2">
            <Sparkles size={12} className="text-accent" aria-hidden /> Next step
          </div>
          <h2 id="ask-h" className="text-xl font-bold">
            What do you want to build or change?
          </h2>
          <p className="mt-1.5 max-w-prose text-sm text-muted">
            Describe it in a few sentences. Lodestone sizes the job, writes a plan for you to approve, then works
            through it task by task.
          </p>
          <Textarea
            aria-label="What do you want to build or change?"
            disabled
            placeholder="Planning arrives in the next phase of Lodestone."
            className="mt-5 min-h-28"
          />
          <div className="mt-3 flex justify-end">
            <Button variant="primary" disabled>
              Plan it
            </Button>
          </div>
        </section>
        <section aria-labelledby="activity-h" className="space-y-3">
          <h2 id="activity-h" className="micro">
            Recent activity
          </h2>
          <Activity projectId={project.id} />
        </section>
      </div>
    </div>
  );
}

/** A project with its tabs. Tabs other than Overview fill in as phases land. */
export function ProjectScreen() {
  const { id: projectId = "", tab = "overview" } = useParams();
  const navigate = useNavigate();
  const project = useProject(projectId);
  const del = useDeleteProject();
  const [deleting, setDeleting] = useState(false);

  if (project.isPending)
    return (
      <div className="mx-auto max-w-6xl px-8 py-10">
        <LoadingState />
      </div>
    );
  if (project.isError)
    return (
      <div className="mx-auto max-w-6xl px-8 py-10">
        <ErrorState error={project.error} onRetry={() => project.refetch()} />
      </div>
    );
  const p = project.data;

  return (
    <div className="mx-auto max-w-6xl px-8 pt-10 pb-12">
      <PageHeader
        eyebrow="Project"
        title={
          <span className="flex items-center gap-3">
            <span className="truncate">{p.name}</span>
            <StatusBadge kind="project" status={p.status} />
          </span>
        }
        actions={
          <Button variant="ghost" size="icon" onClick={() => setDeleting(true)} aria-label="Delete project">
            <Trash2 size={16} aria-hidden />
          </Button>
        }
      >
        <div className="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted">
          <span className="flex min-w-0 items-center gap-1.5">
            <Folder size={12} className="shrink-0 text-faint" aria-hidden />
            <span className="truncate">{p.root_path}</span>
          </span>
          {p.stack_hint && (
            <span className="flex items-center gap-1.5">
              <Layers size={12} className="text-faint" aria-hidden />
              {p.stack_hint}
            </span>
          )}
        </div>
      </PageHeader>

      <Tabs.Root value={tab} onValueChange={(t) => navigate(`/p/${p.id}/${t}`)} className="mt-8">
        <Tabs.List aria-label="Project sections" className="scrollbar-thin flex gap-1 overflow-x-auto border-b border-line">
          {PROJECT_TABS.map((t) => (
            <Tabs.Trigger
              key={t.id}
              value={t.id}
              className="relative -mb-px shrink-0 border-b-2 border-transparent px-3 pt-1 pb-2.5 text-sm text-muted transition-colors duration-150 hover:text-fg data-[state=active]:border-accent data-[state=active]:text-fg"
            >
              {t.label}
            </Tabs.Trigger>
          ))}
        </Tabs.List>
        <Tabs.Content value="overview" className="pt-8 focus-visible:outline-none">
          <Overview project={p} />
        </Tabs.Content>
        {PROJECT_TABS.filter((t) => t.id !== "overview").map((t) => (
          <Tabs.Content key={t.id} value={t.id} className="pt-8 focus-visible:outline-none">
            <EmptyState
              icon={<Hammer size={22} aria-hidden />}
              title={`${t.label} isn't built yet`}
              description="This tab arrives in a later phase."
            />
          </Tabs.Content>
        ))}
      </Tabs.Root>

      <ConfirmDialog
        open={deleting}
        onOpenChange={setDeleting}
        title={`Delete “${p.name}”?`}
        description="This removes Lodestone's records for this project (plans, tasks, runs). The folder on disk and its files are not touched."
        confirmLabel="Delete project"
        busy={del.isPending}
        onConfirm={() =>
          del.mutate(
            { id: p.id, workspaceId: p.workspace_id },
            {
              onSuccess: () => {
                toast.success("Project deleted");
                navigate(`/w/${p.workspace_id}`);
              },
              onError: (e) => toast.error(errorMessage(e)),
            },
          )
        }
      />
    </div>
  );
}
