import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { Folder, FolderOpen, FolderPlus } from "lucide-react";
import { useState } from "react";
import { Link, useNavigate, useParams } from "react-router";
import { toast } from "sonner";
import type { ProjectSummary } from "@/bindings";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { Field, Input } from "@/components/ui/Field";
import { PageHeader } from "@/components/ui/PageHeader";
import { SegmentedBar } from "@/components/ui/SegmentedBar";
import { EmptyState, ErrorState, LoadingState, Skeleton } from "@/components/ui/States";
import { StatusBadge, statusTone } from "@/components/ui/StatusBadge";
import { WorkspaceChip } from "@/components/ui/WorkspaceChip";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { formatRelative, formatTokens, formatUsd } from "@/lib/format";
import { useCreateProject, useProjects, useWorkspace } from "@/queries/hooks";

/** Last path segment, used as the default project name. */
export function folderName(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? "";
}

/** Choose a folder and name for a new project. */
function NewProjectDialog({
  workspaceId,
  onOpenChange,
}: {
  workspaceId: string;
  onOpenChange: (open: boolean) => void;
}) {
  const [rootPath, setRootPath] = useState("");
  const [name, setName] = useState("");
  const [stackHint, setStackHint] = useState("");
  const create = useCreateProject();
  const navigate = useNavigate();

  async function chooseFolder() {
    const picked = await openDialog({ directory: true, multiple: false, title: "Choose the project folder" });
    if (typeof picked === "string") {
      setRootPath(picked);
      if (!name) setName(folderName(picked));
    }
  }

  return (
    <Dialog open onOpenChange={onOpenChange} title="New project" description="Pick the folder Lodestone will work in.">
      <form
        className="space-y-4"
        onSubmit={(e) => {
          e.preventDefault();
          create.mutate(
            { workspace_id: workspaceId, name, root_path: rootPath, stack_hint: stackHint },
            {
              onSuccess: (p) => {
                toast.success(`Project “${p.name}” created`);
                onOpenChange(false);
                navigate(`/p/${p.id}`);
              },
            },
          );
        }}
      >
        <Field label="Folder" error={create.error ? errorMessage(create.error) : null}>
          {(id, d) => (
            <div className="flex gap-2">
              <Input
                id={id}
                aria-describedby={d}
                value={rootPath}
                onChange={(e) => setRootPath(e.target.value)}
                placeholder="/home/you/code/my-app"
                required
              />
              <Button onClick={chooseFolder} className="h-9">
                <FolderOpen size={16} aria-hidden /> Browse
              </Button>
            </div>
          )}
        </Field>
        <Field label="Name" hint="Defaults to the folder name.">
          {(id, d) => <Input id={id} aria-describedby={d} value={name} onChange={(e) => setName(e.target.value)} />}
        </Field>
        <Field label="Stack hint" hint="Optional, e.g. “Rust + React”.">
          {(id, d) => (
            <Input id={id} aria-describedby={d} value={stackHint} onChange={(e) => setStackHint(e.target.value)} />
          )}
        </Field>
        <div className="flex justify-end gap-2">
          <Button onClick={() => onOpenChange(false)}>Cancel</Button>
          <Button type="submit" variant="primary" disabled={create.isPending || !rootPath.trim()}>
            Create project
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

/** Project card: status, progress, tokens, last activity. */
export function ProjectCard({ summary }: { summary: ProjectSummary }) {
  const { project, tasks_done, tasks_total, weighted_tokens, usage, last_activity } = summary;
  const tone = statusTone(project.status, "project");
  return (
    <Link
      to={`/p/${project.id}`}
      className="card group flex h-full flex-col p-5 transition duration-150 hover:-translate-y-px hover:border-accent/40 hover:shadow-[var(--ls-shadow-card),0_8px_24px_-12px_var(--ls-glow)] focus-visible:outline-offset-2"
    >
      <div className="flex items-center justify-between gap-3">
        <StatusBadge kind="project" status={project.status} />
        <span className="text-xs text-muted">{last_activity ? formatRelative(last_activity) : "No activity"}</span>
      </div>
      <h3 className="mt-4 truncate text-base font-bold transition-colors group-hover:text-accent">{project.name}</h3>
      <p className="mt-0.5 flex min-w-0 items-center gap-1.5 text-xs text-muted">
        <Folder size={12} className="shrink-0 text-faint" aria-hidden />
        <span className="truncate">{project.root_path}</span>
      </p>
      <div className="mt-auto pt-5">
        <SegmentedBar done={tasks_done} total={tasks_total} label={`${project.name} progress`} />
        <dl className="mt-3 grid grid-cols-3 gap-2 text-xs">
          <div>
            <dt className="sr-only">Tasks</dt>
            <dd className="tabular-nums">
              <span className={tone === "done" ? "text-st-done" : "text-fg"}>{tasks_done}</span>
              <span className="text-muted">/{tasks_total} tasks</span>
            </dd>
          </div>
          <div className="text-center">
            <dt className="sr-only">Tokens</dt>
            <dd className="text-muted tabular-nums">{formatTokens(weighted_tokens)} tok</dd>
          </div>
          <div className="text-right">
            <dt className="sr-only">Cost</dt>
            <dd className="text-muted tabular-nums">{usage.cost_usd ? formatUsd(usage.cost_usd) : "—"}</dd>
          </div>
        </dl>
      </div>
    </Link>
  );
}

function Stat({ label, value, tone }: { label: string; value: string; tone?: string }) {
  return (
    <div className="px-5 py-4">
      <div className="micro">{label}</div>
      <div className={cn("mt-1 text-xl font-bold tabular-nums", tone)}>{value}</div>
    </div>
  );
}

/** Totals across a workspace's projects. */
function WorkspaceStats({ projects }: { projects: ProjectSummary[] }) {
  const running = projects.filter((p) => p.project.status === "running").length;
  const waiting = projects.filter((p) => p.project.status === "awaiting_approval").length;
  const tokens = projects.reduce((n, p) => n + p.weighted_tokens, 0);
  const cost = projects.reduce((n, p) => n + (p.usage.cost_usd ?? 0), 0);
  return (
    <div className="card grid grid-cols-4 divide-x divide-line">
      <Stat label="Projects" value={String(projects.length)} />
      <Stat label="Running" value={String(running)} tone={running ? "text-st-progress" : undefined} />
      <Stat label="Awaiting approval" value={String(waiting)} tone={waiting ? "text-st-human" : undefined} />
      <Stat label="Tokens · cost" value={`${formatTokens(tokens)} · ${cost ? formatUsd(cost) : "$0"}`} />
    </div>
  );
}

/** Workspace home: project cards and "New project". */
export function WorkspaceHome() {
  const { ws: workspaceId = "" } = useParams();
  const workspace = useWorkspace(workspaceId);
  const projects = useProjects(workspaceId);
  const [creating, setCreating] = useState(false);

  if (workspace.isError)
    return (
      <div className="mx-auto max-w-6xl px-8 py-10">
        <ErrorState error={workspace.error} onRetry={() => workspace.refetch()} />
      </div>
    );

  return (
    <div className="mx-auto max-w-6xl space-y-8 px-8 py-10">
      <PageHeader
        eyebrow={
          workspace.data ? (
            <span className="flex items-center gap-2">
              <WorkspaceChip id={workspace.data.id} name={workspace.data.name} className="size-4 text-[0.625rem]" />
              Workspace
            </span>
          ) : (
            "Workspace"
          )
        }
        title={workspace.data?.name ?? <Skeleton className="h-8 w-48" />}
        description={workspace.data?.description || undefined}
        actions={
          <Button variant="primary" onClick={() => setCreating(true)}>
            <FolderPlus size={16} aria-hidden /> New project
          </Button>
        }
      />

      {projects.isPending && <LoadingState />}
      {projects.isError && <ErrorState error={projects.error} onRetry={() => projects.refetch()} />}
      {projects.data?.length === 0 && (
        <EmptyState
          icon={<FolderPlus size={22} aria-hidden />}
          title="No projects in this workspace"
          description="A project is a folder on your computer that Lodestone builds in, task by task."
          action={
            <Button variant="primary" onClick={() => setCreating(true)}>
              Add a project
            </Button>
          }
        />
      )}
      {projects.data && projects.data.length > 0 && (
        <>
          <WorkspaceStats projects={projects.data} />
          <section aria-labelledby="projects-h" className="space-y-3">
            <h2 id="projects-h" className="micro">
              Projects
            </h2>
            <ul className="grid grid-cols-[repeat(auto-fill,minmax(18rem,1fr))] gap-4">
              {projects.data.map((s) => (
                <li key={s.project.id}>
                  <ProjectCard summary={s} />
                </li>
              ))}
            </ul>
          </section>
        </>
      )}

      {creating && <NewProjectDialog workspaceId={workspaceId} onOpenChange={setCreating} />}
    </div>
  );
}
