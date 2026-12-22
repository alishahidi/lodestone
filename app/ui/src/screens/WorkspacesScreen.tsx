import { ArrowRight, Layers, Pencil, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router";
import { toast } from "sonner";
import type { Workspace } from "@/bindings";
import { Button } from "@/components/ui/Button";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { Dialog } from "@/components/ui/Dialog";
import { Field, Input, Textarea } from "@/components/ui/Field";
import { PageHeader } from "@/components/ui/PageHeader";
import { EmptyState, ErrorState, LoadingState } from "@/components/ui/States";
import { WorkspaceChip } from "@/components/ui/WorkspaceChip";
import { errorMessage } from "@/lib/errors";
import { formatRelative } from "@/lib/format";
import { useCreateWorkspace, useDeleteWorkspace, useUpdateWorkspace, useWorkspaces } from "@/queries/hooks";

/** Create or rename a workspace. `workspace` set means edit. */
export function WorkspaceDialog({
  open,
  onOpenChange,
  workspace,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  workspace?: Workspace;
}) {
  const [name, setName] = useState(workspace?.name ?? "");
  const [description, setDescription] = useState(workspace?.description ?? "");
  const create = useCreateWorkspace();
  const update = useUpdateWorkspace();
  const pending = create.isPending || update.isPending;
  const error = create.error ?? update.error;

  function submit() {
    const onSuccess = () => {
      toast.success(workspace ? "Workspace renamed" : "Workspace created");
      onOpenChange(false);
    };
    if (workspace) update.mutate({ id: workspace.id, name, description }, { onSuccess });
    else create.mutate({ name, description }, { onSuccess });
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange} title={workspace ? "Rename workspace" : "New workspace"}>
      <form
        className="space-y-4"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <Field label="Name" error={error ? errorMessage(error) : null}>
          {(id, d) => (
            <Input id={id} aria-describedby={d} value={name} onChange={(e) => setName(e.target.value)} autoFocus required />
          )}
        </Field>
        <Field label="Description" hint="Optional.">
          {(id, d) => (
            <Textarea id={id} aria-describedby={d} value={description} onChange={(e) => setDescription(e.target.value)} />
          )}
        </Field>
        <div className="flex justify-end gap-2">
          <Button onClick={() => onOpenChange(false)}>Cancel</Button>
          <Button type="submit" variant="primary" disabled={pending || !name.trim()}>
            {workspace ? "Save" : "Create workspace"}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

/** One workspace as a card; the whole card opens it, actions sit on top. */
function WorkspaceCard({ w, onEdit, onDelete }: { w: Workspace; onEdit: () => void; onDelete: () => void }) {
  return (
    <li className="card group relative flex flex-col p-5 transition duration-150 hover:-translate-y-px hover:border-accent/40 hover:shadow-[var(--ls-shadow-card),0_8px_24px_-12px_var(--ls-glow)]">
      <div className="flex items-start gap-3">
        <WorkspaceChip id={w.id} name={w.name} className="size-8 rounded-md text-sm" />
        <div className="min-w-0 flex-1">
          <Link
            to={`/w/${w.id}`}
            className="block truncate text-base font-bold after:absolute after:inset-0 after:rounded-[inherit] focus-visible:outline-none focus-visible:after:outline-2 focus-visible:after:outline-accent"
          >
            {w.name}
          </Link>
          <p className="mt-0.5 line-clamp-2 min-h-10 text-sm text-muted">{w.description || "No description"}</p>
        </div>
        <div className="absolute top-3 right-3 z-10 flex rounded-md bg-surface opacity-0 transition-opacity duration-150 group-focus-within:opacity-100 group-hover:opacity-100">
          <Button size="icon" variant="ghost" onClick={onEdit} aria-label={`Rename ${w.name}`}>
            <Pencil size={14} aria-hidden />
          </Button>
          <Button size="icon" variant="ghost" onClick={onDelete} aria-label={`Delete ${w.name}`}>
            <Trash2 size={14} aria-hidden />
          </Button>
        </div>
      </div>
      <div className="mt-4 flex items-center justify-between border-t border-line pt-3 text-xs text-muted">
        <span>Created {formatRelative(w.created_at)}</span>
        <ArrowRight size={14} className="text-faint transition group-hover:translate-x-0.5 group-hover:text-accent" aria-hidden />
      </div>
    </li>
  );
}

/** Workspaces list: create, rename, delete (with confirmation). */
export function WorkspacesScreen() {
  const workspaces = useWorkspaces();
  const del = useDeleteWorkspace();
  const [creating, setCreating] = useState(false);
  const [editing, setEditing] = useState<Workspace | null>(null);
  const [deleting, setDeleting] = useState<Workspace | null>(null);
  const count = workspaces.data?.length ?? 0;

  return (
    <div className="mx-auto max-w-6xl space-y-8 px-8 py-10">
      <PageHeader
        eyebrow={workspaces.data ? `${count} ${count === 1 ? "workspace" : "workspaces"}` : "Overview"}
        title="Workspaces"
        description="Each workspace groups related projects and shares a budget."
        actions={
          <Button variant="primary" onClick={() => setCreating(true)}>
            <Plus size={16} aria-hidden /> New workspace
          </Button>
        }
      />

      {workspaces.isPending && <LoadingState />}
      {workspaces.isError && <ErrorState error={workspaces.error} onRetry={() => workspaces.refetch()} />}
      {workspaces.data?.length === 0 && (
        <EmptyState
          icon={<Layers size={22} aria-hidden />}
          title="No workspaces yet"
          description="A workspace groups related projects and shares a budget. Start with one for your own projects."
          action={
            <Button variant="primary" onClick={() => setCreating(true)}>
              Create your first workspace
            </Button>
          }
        />
      )}
      {workspaces.data && workspaces.data.length > 0 && (
        <ul className="grid grid-cols-[repeat(auto-fill,minmax(18rem,1fr))] gap-4">
          {workspaces.data.map((w) => (
            <WorkspaceCard key={w.id} w={w} onEdit={() => setEditing(w)} onDelete={() => setDeleting(w)} />
          ))}
        </ul>
      )}

      {creating && <WorkspaceDialog open onOpenChange={setCreating} />}
      {editing && <WorkspaceDialog open workspace={editing} onOpenChange={(o) => !o && setEditing(null)} />}
      <ConfirmDialog
        open={deleting !== null}
        onOpenChange={(o) => !o && setDeleting(null)}
        title={`Delete “${deleting?.name ?? ""}”?`}
        description="This removes the workspace and Lodestone's records of its projects (plans, tasks, runs). Project folders on disk are not touched."
        confirmLabel="Delete workspace"
        busy={del.isPending}
        onConfirm={() =>
          deleting &&
          del.mutate(deleting.id, {
            onSuccess: () => {
              toast.success("Workspace deleted");
              setDeleting(null);
            },
            onError: (e) => toast.error(errorMessage(e)),
          })
        }
      />
    </div>
  );
}
