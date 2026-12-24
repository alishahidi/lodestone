import { Navigate, useNavigate, useParams } from "react-router";
import { toast } from "sonner";
import type { Project } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { OpenIn } from "@/components/OpenIn";
import { StatusLabel } from "@/components/Status";
import { Tabs } from "@/components/Tabs";
import { errorMessage } from "@/lib/errors";
import { shortPath } from "@/lib/path";
import { waitingIn } from "@/lib/waiting";
import { useHealth, useHomeDir, usePauseProject, useProject, useStartProject, useWorkNow } from "@/queries/hooks";
import { ProjectLibrary } from "@/screens/library/LibraryScreen";
import { NeedsBand } from "@/screens/needs/NeedsBand";
import { ProjectReports } from "@/screens/reports/ProjectReports";
import { useLater } from "@/stores/later";
import { Budget } from "./Budget";
import { Board } from "./board/Board";
import { Graph } from "./graph/Graph";
import { Overview } from "./Overview";
import { Plan } from "./Plan";
import { Roadmap } from "./roadmap/Roadmap";
import { Settings } from "./Settings";

/** Tabs of the project screen, in order. */
const tabs = ["overview", "plan", "roadmap", "board", "graph", "budget", "library", "reports", "settings"];

function tabLabel(tab: string): string {
  return tab.charAt(0).toUpperCase() + tab.slice(1);
}

/** One button, so that it keeps the focus when it changes. */
function PauseOrResume({ project: { id, status } }: { project: Project }) {
  const start = useStartProject(id);
  const pause = usePauseProject(id);
  const claudeMissing = useHealth().data?.claude.found === false;
  const paused = status === "paused";
  const missing = paused && claudeMissing;
  const change = paused ? start : pause;
  const say = { onError: (e: unknown) => void toast.error(errorMessage(e)) };
  return (
    <Button
      disabled={missing || (!paused && status !== "running")}
      title={missing ? "Claude Code is not found" : paused || status === "running" ? undefined : "Nothing is running"}
      onClick={() => !change.isPending && change.mutate(undefined, say)}
    >
      <Icon name={paused ? "play" : "pause"} />
      {paused ? "Resume project" : "Pause project"}
    </Button>
  );
}

function Header({ project: p }: { project: Project }) {
  const home = useHomeDir();
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-x-4 gap-y-2">
      <h1 className="truncate text-xl font-bold">{p.name}</h1>
      <StatusLabel status={p.status} />
      {p.stack_hint && <span className="text-fg2">{p.stack_hint}</span>}
      <span className="path truncate" title={p.root_path}>
        {shortPath(p.root_path, home)}
      </span>
      <span className="ml-auto flex items-center gap-2">
        <OpenIn of={{ kind: "project", id: p.id }} name={p.name} />
        <PauseOrResume project={p} />
      </span>
    </div>
  );
}

/** What needs the user in this project, on every tab. */
function Needs({ project, tab }: { project: Project; tab: string }) {
  const work = useWorkNow(project.workspace_id);
  const later = useLater((s) => s.plans);
  // The Plan tab shows the plan itself.
  const isShown = (kind: string) => tab !== "plan" || kind === "ask" || kind === "task";
  const waiting = work.data ? waitingIn(work.data, later).filter((w) => w.projectId === project.id && isShown(w.kind)) : [];
  return (
    <>
      <OldData title="Could not read what needs you" query={work} />
      <NeedsBand key={project.id} waiting={waiting} />
    </>
  );
}

function TabContent({ tab, project }: { tab: string; project: Project }) {
  if (tab === "overview") return <Overview key={project.id} project={project} />;
  if (tab === "plan") return <Plan key={project.id} project={project} />;
  if (tab === "roadmap") return <Roadmap key={project.id} project={project} />;
  if (tab === "board") return <Board key={project.id} project={project} />;
  if (tab === "graph") return <Graph key={project.id} project={project} />;
  if (tab === "budget") return <Budget key={project.id} project={project} />;
  if (tab === "library") return <ProjectLibrary key={project.id} project={project} />;
  if (tab === "settings") return <Settings key={project.id} project={project} />;
  return <ProjectReports key={project.id} project={project} />;
}

/** A project: its header and tabs. The open tab is in the route. */
export function ProjectScreen() {
  const { id = "", tab = "overview" } = useParams();
  const navigate = useNavigate();
  const project = useProject(id);

  if (project.isError && !project.data) {
    return (
      <ErrorState title="Could not load this project" error={project.error} onRetry={() => project.refetch()} />
    );
  }
  if (!project.data) return <LoadingState label="Loading project" rows={8} />;
  if (!tabs.includes(tab)) return <Navigate to={`/p/${id}`} replace />;

  const p = project.data;
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <Header project={p} />
      <Needs project={p} tab={tab} />
      <Tabs
        label={p.name}
        value={tab}
        onValueChange={(t) => navigate(`/p/${p.id}/${t}`)}
        items={tabs.map((t) => ({
          value: t,
          label: tabLabel(t),
          content: <TabContent tab={t} project={p} />,
        }))}
      />
    </div>
  );
}
