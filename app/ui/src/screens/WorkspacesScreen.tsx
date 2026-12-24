import { useQueryClient } from "@tanstack/react-query";
import { useId, useState, type FormEvent } from "react";
import { Link } from "react-router";
import { toast } from "sonner";
import type { ProjectSummary, Workspace } from "@/bindings";
import { Button } from "@/components/Button";
import { DataTable, type Column } from "@/components/DataTable";
import { DeleteDialog } from "@/components/DeleteDialog";
import { Dialog } from "@/components/Dialog";
import { EmptyState, ErrorState, LoadingState, Skeleton } from "@/components/Feedback";
import { Field, Input } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { PageHeader } from "@/components/PageHeader";
import { StatusLabel } from "@/components/Status";
import { useLate } from "@/lib/useLate";
import { errorMessage } from "@/lib/errors";
import { MAX_NAME_LENGTH } from "@/lib/names";
import { formatMillions, formatRelative, plural } from "@/lib/format";
import {
  useCreateWorkspace,
  useDeleteWorkspace,
  useProjectsByWorkspace,
  useUpdateWorkspace,
  useWorkspaces,
  type WorkspaceProjects,
} from "@/queries/hooks";
import { qk } from "@/queries/keys";

/** The open dialog, if any. */
type Open = { kind: "create" } | { kind: "rename" | "delete"; workspace: Workspace } | null;

/** Creates a workspace, or renames `workspace` when it is given. */
function NameDialog({ workspace, onClose }: { workspace?: Workspace; onClose: () => void }) {
  const [name, setName] = useState(workspace?.name ?? "");
  const create = useCreateWorkspace();
  const update = useUpdateWorkspace();
  const formId = useId();
  const error = create.error ?? update.error;
  const busy = create.isPending || update.isPending;

  function submit(e: FormEvent) {
    e.preventDefault();
    const onSuccess = () => {
      toast.success(workspace ? "Workspace renamed" : "Workspace created");
      onClose();
    };
    if (workspace) update.mutate({ id: workspace.id, name, description: workspace.description }, { onSuccess });
    else create.mutate({ name, description: "" }, { onSuccess });
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      busy={busy}
      title={workspace ? "Rename workspace" : "New workspace"}
      footer={
        <>
          <Button variant="quiet" onClick={onClose} disabled={busy}>
            Cancel
          </Button>
          <Button variant="primary" type="submit" form={formId} busy={busy} disabled={!name.trim()} why={!name.trim() && "Write a name first"}>
            {workspace ? "Rename" : "Create workspace"}
          </Button>
        </>
      }
    >
      <form id={formId} className="flex flex-col gap-4" onSubmit={submit}>
        <Field label="Name" error={error ? errorMessage(error) : null}>
          {({ id, describedBy, invalid }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              aria-invalid={invalid}
              value={name}
              maxLength={MAX_NAME_LENGTH}
              onChange={(e) => setName(e.target.value)}
              placeholder="Acme Platform"
            />
          )}
        </Field>
        {!workspace && <p className="text-fg2">You add project folders next.</p>}
      </form>
    </Dialog>
  );
}

function DeleteWorkspace({
  workspace,
  projects,
  onClose,
}: {
  workspace: Workspace;
  projects: ProjectSummary[] | undefined;
  onClose: () => void;
}) {
  const del = useDeleteWorkspace();
  const what = projects ? plural(projects.length, "project") : "projects";
  return (
    <DeleteDialog
      name={workspace.name}
      kind="workspace"
      busy={del.isPending}
      error={del.error ? errorMessage(del.error) : null}
      onClose={onClose}
      onConfirm={() =>
        del.mutate(workspace.id, {
          onSuccess: () => {
            toast.success(`${workspace.name} deleted`);
            onClose();
          },
        })
      }
    >
      This removes its {what}, plans and history from Lodestone. <b>Files on disk are never touched</b>, and commits
      already made stay in your repositories.
    </DeleteDialog>
  );
}

/** Numbers of one workspace, added up from its projects. */
function totals(projects: ProjectSummary[]) {
  return {
    running: projects.filter((s) => s.project.status === "running").length,
    tokens: projects.reduce((n, s) => n + s.weighted_tokens, 0),
    lastActivity: Math.max(0, ...projects.map((s) => s.last_activity ?? 0)),
  };
}

interface Row extends WorkspaceProjects {
  workspace: Workspace;
}

function columns(open: (dialog: Open) => void): Column<Row>[] {
  return [
    {
      key: "name",
      header: "Name",
      width: "30%",
      cell: ({ workspace: w }) => (
        <Link to={`/w/${w.id}`} title={w.name}>
          <b>{w.name}</b>
        </Link>
      ),
    },
    { key: "projects", header: "Projects", width: "10%", align: "right", cell: (r) => r.projects?.length },
    {
      key: "now",
      header: "Now",
      width: "18%",
      className: "pl-8",
      cell: ({ projects, error }) => {
        if (!projects && error) return <StatusLabel status="failed">unknown</StatusLabel>;
        if (!projects) return <Awaited />;
        const { running } = totals(projects);
        return running ? (
          <StatusLabel status="running">{running} running</StatusLabel>
        ) : (
          <StatusLabel status="todo">idle</StatusLabel>
        );
      },
    },
    {
      key: "tokens",
      header: "Tokens",
      width: "14%",
      align: "right",
      cell: ({ projects }) => projects && formatMillions(totals(projects).tokens),
    },
    {
      key: "last",
      header: "Last activity",
      width: "14%",
      align: "right",
      cell: ({ projects }) => {
        if (!projects) return null;
        const last = totals(projects).lastActivity;
        return <span className="text-fg2">{last ? formatRelative(last) : "never"}</span>;
      },
    },
    {
      key: "manage",
      header: "Manage",
      width: "14%",
      align: "right",
      cell: ({ workspace }) => (
        <>
          <Button
            variant="quiet"
            iconOnly
            aria-label={`Rename ${workspace.name}`}
            onClick={() => open({ kind: "rename", workspace })}
          >
            <Icon name="edit" />
          </Button>
          <Button
            variant="quiet"
            iconOnly
            aria-label={`Delete ${workspace.name}`}
            onClick={() => open({ kind: "delete", workspace })}
          >
            <Icon name="trash" />
          </Button>
        </>
      ),
    },
  ];
}

/** In the place of numbers that are not read yet. */
function Awaited() {
  const isLate = useLate();
  return <span role="status">{isLate && <><Skeleton width="48px" /><span className="sr-only">loading</span></>}</span>;
}

/** Every workspace: create, rename, delete. */
export function WorkspacesScreen() {
  const workspaces = useWorkspaces();
  const projects = useProjectsByWorkspace(workspaces.data?.map((w) => w.id) ?? []);
  const qc = useQueryClient();
  const [dialog, setDialog] = useState<Open>(null);
  const close = () => setDialog(null);

  if (workspaces.isError) {
    return (
      <ErrorState title="Could not load workspaces" error={workspaces.error} onRetry={() => workspaces.refetch()} />
    );
  }
  if (!workspaces.data) return <LoadingState page as="table" label="Loading workspaces" rows={5} />;

  const rows: Row[] = workspaces.data.map((workspace, i) => ({
    workspace,
    projects: projects[i]?.projects,
    error: projects[i]?.error,
  }));
  const unread = rows.find((r) => r.error);
  return (
    <>
      {rows.length === 0 ? (
        <EmptyState
          text="A workspace groups projects that belong together. Create one to begin."
          action={
            <Button variant="primary" onClick={() => setDialog({ kind: "create" })}>
              Create a workspace
            </Button>
          }
        />
      ) : (
        <>
          <PageHeader title="Workspaces">
            <Button variant="primary" onClick={() => setDialog({ kind: "create" })}>
              <Icon name="plus" />
              New workspace
            </Button>
          </PageHeader>
          <DataTable label="Workspaces" columns={columns(setDialog)} rows={rows} rowKey={(r) => r.workspace.id} />
          {unread && (
            <ErrorState
              title={`Could not read the projects of ${unread.workspace.name}`}
              error={unread.error}
              onRetry={() => qc.invalidateQueries({ queryKey: qk.allProjects })}
            />
          )}
          <p className="text-fg2">Workspaces live in Lodestone. Your project folders stay where they are.</p>
        </>
      )}
      {dialog?.kind === "create" && <NameDialog onClose={close} />}
      {dialog?.kind === "rename" && <NameDialog workspace={dialog.workspace} onClose={close} />}
      {dialog?.kind === "delete" && (
        <DeleteWorkspace
          workspace={dialog.workspace}
          projects={rows.find((r) => r.workspace.id === dialog.workspace.id)?.projects}
          onClose={close}
        />
      )}
    </>
  );
}
