import type { ReactNode } from "react";
import { Navigate, useNavigate, useParams } from "react-router";
import type { Project, ProjectLibraryState } from "@/bindings";
import { LinkButton } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { Segmented } from "@/components/Segmented";
import { Tabs } from "@/components/Tabs";
import { useProjects, useWorkspaces } from "@/queries/hooks";
import { useLibraryItems, useLibraryProjects } from "@/queries/library";
import { Apply } from "./Apply";
import { Drift } from "./Drift";
import { Effective } from "./Effective";
import { Items } from "./Items";
import { Packs } from "./Packs";
import { Precedence } from "./Precedence";
import { Who } from "./Who";

/** Every tab with the views behind it. The first one opens with the tab, and the address names the view. */
const tabs = [
  { value: "items", label: "Everything", views: ["items"] },
  { value: "effective", label: "What Claude reads", views: ["effective"] },
  { value: "precedence", label: "Who wins", views: ["precedence"] },
  { value: "projects", label: "Who gets what", views: ["projects"] },
  { value: "apply", label: "Files in projects", views: ["apply", "drift"] },
  { value: "packs", label: "Packs", views: ["packs"] },
];

/** Reads every project of the workspace beside the library, for the tabs that need it. */
function Beside({ workspaceId, children }: {
  workspaceId: string;
  children: (projects: ProjectLibraryState[], again: { busy: boolean; run: () => void }) => ReactNode;
}) {
  const found = useLibraryProjects(workspaceId);
  if (found.data) {
    if (found.data.length === 0) {
      return (
        <EmptyState
          text="The library goes into projects, and this workspace has none yet."
          action={<LinkButton to={`/w/${workspaceId}/projects`}>Open Projects</LinkButton>}
        />
      );
    }
    return (
      <div className="flex min-w-0 flex-col gap-4">
        <OldData title="Could not compare again" query={found} />
        {children(found.data, { busy: found.isFetching, run: () => void found.refetch() })}
      </div>
    );
  }
  if (found.isError) {
    return <ErrorState title="Could not compare your projects" error={found.error} onRetry={() => found.refetch()} />;
  }
  return <LoadingState as="split" label="Comparing your projects with the library" rows={8} />;
}

function EffectiveTab({ workspaceId }: { workspaceId: string }) {
  const projects = useProjects(workspaceId);
  if (projects.data) return <Effective projects={projects.data} itemPath={(id) => `/w/${workspaceId}/library?item=${id}`} />;
  if (projects.isError) {
    return <ErrorState title="Could not load the projects" error={projects.error} onRetry={() => projects.refetch()} />;
  }
  return <LoadingState as="split" label="Loading the projects" rows={8} />;
}

function WhoTab({ workspaceId }: { workspaceId: string }) {
  const items = useLibraryItems(workspaceId);
  const projects = useProjects(workspaceId);
  if (items.data && projects.data) {
    return (
      <div className="flex min-w-0 flex-col gap-4">
        <OldData title="Could not load the library again" query={items} />
        <Who workspaceId={workspaceId} items={items.data} projects={projects.data} />
      </div>
    );
  }
  const failed = [items, projects].find((q) => q.isError);
  if (failed) return <ErrorState title="Could not load the library" error={failed.error} onRetry={() => failed.refetch()} />;
  return <LoadingState as="split" label="Loading what each project gets" rows={8} />;
}

function PacksTab({ workspaceId }: { workspaceId: string }) {
  const workspaces = useWorkspaces();
  const name = workspaces.data?.find((w) => w.id === workspaceId)?.name;
  if (name !== undefined) return <Packs workspaceId={workspaceId} name={name} />;
  if (workspaces.isPending) return <LoadingState as="split" label="Loading the packs" rows={8} />;
  return <ErrorState title="Could not load the packs" error={workspaces.error ?? new Error("That workspace no longer exists.")} onRetry={() => void workspaces.refetch()} />;
}

function TabContent({ tab, workspaceId }: { tab: string; workspaceId: string }) {
  switch (tab) {
    case "projects":
      return <WhoTab workspaceId={workspaceId} />;
    case "precedence":
      return <Precedence workspaceId={workspaceId} />;
    case "apply":
      return <Beside workspaceId={workspaceId}>{(projects) => <Apply projects={projects} />}</Beside>;
    case "drift":
      return (
        <Beside workspaceId={workspaceId}>
          {(projects, { busy, run }) => (
            <Drift projects={projects} busy={busy} onCheck={run} applyPath={(id) => `/w/${workspaceId}/library/apply?project=${id}`} />
          )}
        </Beside>
      );
    case "effective":
      return <EffectiveTab workspaceId={workspaceId} />;
    default:
      return <PacksTab workspaceId={workspaceId} />;
  }
}

/** Everything that guides the agents of a workspace. The open view is in the route. */
export function LibraryScreen() {
  const { ws = "", tab = "items" } = useParams();
  const navigate = useNavigate();
  const home = `/w/${ws}/library`;
  const open = tabs.find((t) => t.views.includes(tab));
  if (!open) return <Navigate to={home} replace />;
  const show = (view: string) => navigate(view === "items" ? home : `${home}/${view}`);
  return (
    <Tabs
      title="Library"
      label="Library"
      value={open.value}
      onValueChange={show}
      items={tabs.map((t) => ({
        value: t.value,
        label: t.label,
        content:
          t.value === "items" ? (
            <Items key={ws} shelf={{ workspaceId: ws, project: null }} />
          ) : (
            <div className="scroll flex flex-1 flex-col gap-4 p-4">
              {t.views.length > 1 && (
                <Segmented
                  label="Files in projects"
                  value={tab}
                  onChange={show}
                  options={[{ value: "apply", label: "Write them" }, { value: "drift", label: "What differs" }]}
                />
              )}
              <TabContent key={`${ws} ${tab}`} tab={t.views.includes(tab) ? tab : t.value} workspaceId={ws} />
            </div>
          ),
      }))}
    />
  );
}

/** The library as one project has it. A change here is only for this project. */
export function ProjectLibrary({ project }: { project: Project }) {
  const workspace = useWorkspaces().data?.find((w) => w.id === project.workspace_id);
  return (
    <div className="flex min-w-0 flex-col gap-4">
      <div className="flex min-w-0 flex-wrap items-center gap-x-4 gap-y-2">
        <p className="min-w-0 flex-1 text-fg2">
          {`Inherited items come from the ${workspace?.name ?? "workspace"} library. Editing one here creates an override for this project only. Lodestone's sessions get all of it by themselves, so this project needs no files.`}
        </p>
        <LinkButton to={`/w/${project.workspace_id}/library/apply?project=${project.id}`}>Write it as files (optional)</LinkButton>
      </div>
      <div className="flex h-[max(420px,calc(100vh-320px))] min-w-0 flex-col border border-line">
        <Items shelf={{ workspaceId: project.workspace_id, project: { id: project.id, name: project.name } }} />
      </div>
    </div>
  );
}
