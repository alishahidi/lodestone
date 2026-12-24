import { Navigate, useNavigate, useParams } from "react-router";
import type { Project } from "@/bindings";
import { Button } from "@/components/Button";
import { CopyButton } from "@/components/CopyButton";
import { ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { OpenIn } from "@/components/OpenIn";
import { Segmented } from "@/components/Segmented";
import { StatusLabel } from "@/components/Status";
import { Tabs } from "@/components/Tabs";
import { errorMessage } from "@/lib/errors";
import { shortPath } from "@/lib/path";
import { waitingIn, type Waiting } from "@/lib/waiting";
import { useHealth, useHomeDir, usePauseProject, useProject, useStartProject, useWorkNow } from "@/queries/hooks";
import { ProjectLibrary } from "@/screens/library/LibraryScreen";
import { NeedsBand } from "@/screens/needs/NeedsBand";
import { ProjectReports } from "@/screens/reports/ProjectReports";
import { useLater } from "@/stores/later";
import { Budget } from "./Budget";
import { Board } from "./board/Board";
import { Branches } from "./branches/Branches";
import { Code } from "./git/Code";
import { GitBar } from "./git/GitBar";
import { Graph } from "./graph/Graph";
import { Overview } from "./Overview";
import { Plan } from "./Plan";
import { Roadmap } from "./roadmap/Roadmap";
import { Settings } from "./Settings";

/** Tabs of the project screen, in order. Each has one view or two, and each view has its own address. */
const tabs: { name: string; label: string; views: string[] }[] = [
  { name: "overview", label: "Overview", views: ["overview"] },
  { name: "code", label: "Code", views: ["code", "branches"] },
  { name: "plan", label: "Plan", views: ["plan", "roadmap"] },
  { name: "board", label: "Board", views: ["board", "graph"] },
  { name: "usage", label: "Usage", views: ["budget", "reports"] },
  { name: "settings", label: "Settings", views: ["settings", "library"] },
];

const upper = (word: string) => word.charAt(0).toUpperCase() + word.slice(1);

/** One button, so that it keeps the focus when it changes. */
function PauseOrResume({ project: { id, status } }: { project: Project }) {
  const start = useStartProject(id);
  const pause = usePauseProject(id);
  const claudeMissing = useHealth().data?.claude.found === false;
  const paused = status === "paused";
  const missing = paused && claudeMissing;
  const change = paused ? start : pause;
  return (
    <>
      <Button
        disabled={missing || (!paused && status !== "running")}
        why={missing ? "Claude Code is not found" : !paused && status !== "running" && "Nothing is running"}
        onClick={() => !change.isPending && change.mutate(undefined)}
      >
        <Icon name={paused ? "play" : "pause"} />
        {paused ? "Resume project" : "Pause project"}
      </Button>
      {change.isError && (
        <span role="alert" className="min-w-0 text-failed [overflow-wrap:anywhere]">
          {errorMessage(change.error)}
        </span>
      )}
    </>
  );
}

function Header({ project: p }: { project: Project }) {
  const home = useHomeDir();
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-x-4 gap-y-2">
      <h1 dir="auto" className="truncate text-xl font-bold">{p.name}</h1>
      <StatusLabel status={p.status} />
      {p.stack_hint && <span className="text-fg2">{p.stack_hint}</span>}
      <span className="path truncate" title={p.root_path}>
        {shortPath(p.root_path, home)}
      </span>
      <CopyButton iconOnly text={p.root_path} what="the path" />
      <span className="ml-auto flex min-w-0 flex-wrap items-center gap-2">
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
  // The Plan tab shows the plan itself, but not a request that never had one.
  const isShown = (w: Waiting) => tab !== "plan" || w.kind === "ask" || w.kind === "task" || (w.kind === "finished" && Boolean(w.plan.request_id));
  const waiting = work.data ? waitingIn(work.data, later).filter((w) => w.projectId === project.id && isShown(w)) : [];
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
  if (tab === "code") return <Code key={project.id} project={project} />;
  if (tab === "branches") return <Branches key={project.id} project={project} />;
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
  const open = tabs.find((t) => t.views.includes(tab));
  if (!open) return <Navigate to={`/p/${id}`} replace />;

  const p = project.data;
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <Header project={p} />
      <GitBar key={p.id} project={p} isCode={tab === "code"} />
      <Needs project={p} tab={tab} />
      <Tabs
        label={p.name}
        value={open.name}
        onValueChange={(name) => navigate(`/p/${p.id}/${tabs.find((t) => t.name === name)?.views[0] ?? "overview"}`)}
        items={tabs.map(({ name, label, views }) => ({
          value: name,
          label,
          content: (
            <div className="flex min-w-0 flex-col gap-4">
              {views.length > 1 && (
                <Segmented
                  label={`Views of ${label}`}
                  options={views.map((v) => ({ value: v, label: upper(v) }))}
                  value={tab}
                  onChange={(v) => navigate(`/p/${p.id}/${v}`)}
                />
              )}
              <TabContent tab={tab} project={p} />
            </div>
          ),
        }))}
      />
    </div>
  );
}
