import type { ReactNode } from "react";
import { Navigate, useNavigate, useParams } from "react-router";
import type { Project, ProjectLibraryState } from "@/bindings";
import { LinkButton } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { PageHeader } from "@/components/PageHeader";
import { Tabs } from "@/components/Tabs";
import { useProjects, useWorkspaces } from "@/queries/hooks";
import { useLibraryItems, useLibraryProjects } from "@/queries/library";
import { AlignButton } from "@/screens/inbox/AlignButton";
import { Apply } from "./Apply";
import { Drift } from "./Drift";
import { Effective } from "./Effective";
import { Items } from "./Items";
import { Packs } from "./Packs";
import { Precedence } from "./Precedence";
import { Who } from "./Who";

const tabs = [
  { value: "items", label: "Items" },
  { value: "projects", label: "Projects" },
  { value: "precedence", label: "Precedence" },
  { value: "apply", label: "Apply (optional)" },
  { value: "drift", label: "Drift" },
  { value: "effective", label: "Effective instructions" },
  { value: "packs", label: "Packs" },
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
  const name = useWorkspaces().data?.find((w) => w.id === workspaceId)?.name;
  return name === undefined ? <LoadingState as="split" label="Loading the packs" rows={8} /> : <Packs workspaceId={workspaceId} name={name} />;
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
    case "packs":
      return <PacksTab workspaceId={workspaceId} />;
    default:
      return <Items shelf={{ workspaceId, project: null }} />;
  }
}

/** Everything that guides the agents of a workspace. The open tab is in the route. */
export function LibraryScreen() {
  const { ws = "", tab = "items" } = useParams();
  const navigate = useNavigate();
  const name = useWorkspaces().data?.find((w) => w.id === ws)?.name;
  const home = `/w/${ws}/library`;
  if (!tabs.some((t) => t.value === tab)) return <Navigate to={home} replace />;
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <PageHeader title="Library" note={name && `All rules and everything else that guides the agents in ${name}. Read, add and change them here.`}>
        {tab === "items" && (
          <>
            <AlignButton key={ws} workspaceId={ws} />
          </>
        )}
      </PageHeader>
      <Tabs
        label="Library"
        value={tab}
        onValueChange={(t) => navigate(t === "items" ? home : `${home}/${t}`)}
        items={tabs.map((t) => ({ ...t, content: <TabContent key={ws} tab={t.value} workspaceId={ws} /> }))}
      />
    </div>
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
      <Items shelf={{ workspaceId: project.workspace_id, project: { id: project.id, name: project.name } }} />
    </div>
  );
}
