import { Navigate, useNavigate, useParams } from "react-router";
import type { Project } from "@/bindings";
import { Button } from "@/components/Button";
import { CopyButton } from "@/components/CopyButton";
import { ErrorState, OldData, Skeleton } from "@/components/Feedback";
import { shapes, Waits, type Shape } from "@/components/Loading";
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
import { OfferRulesAbove } from "@/screens/library/RulesAbove";
import { NeedsBand } from "@/screens/needs/NeedsBand";
import { ProjectReports } from "@/screens/reports/ProjectReports";
import { Budget } from "./Budget";
import { Board } from "./board/Board";
import { Docs } from "./docs/Docs";
import { Branches } from "./branches/Branches";
import { Code } from "./git/Code";
import { GitBar, GitBarShape } from "./git/GitBar";
import { Graph } from "./graph/Graph";
import { Overview } from "./Overview";
import { Plan } from "./Plan";
import { RequestPage } from "./request/RequestPage";
import { Requests } from "./request/Requests";
import { Roadmap } from "./roadmap/Roadmap";
import { Settings } from "./Settings";

/** Tabs of the project screen, in order. Each has one view or two, and each view has its own address. */
const tabs: { name: string; label: string; views: string[] }[] = [
  { name: "overview", label: "Overview", views: ["overview"] },
  { name: "requests", label: "Requests", views: ["requests"] },
  { name: "code", label: "Code", views: ["code", "branches"] },
  { name: "plan", label: "Plan", views: ["plan", "roadmap"] },
  { name: "board", label: "Board", views: ["board", "graph"] },
  { name: "docs", label: "Documents", views: ["docs"] },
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
        busy={change.isPending}
        disabled={missing || (!paused && status !== "running")}
        why={missing ? "Claude Code is not found" : !paused && status !== "running" && "Nothing is running"}
        onClick={() => change.mutate(undefined)}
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
    <div className="flex min-w-0 flex-wrap items-center gap-x-4 gap-y-2 min-[900px]:flex-nowrap">
      <h1 dir="auto" className="truncate text-xl font-bold min-[900px]:max-w-1/2 min-[900px]:shrink-0">{p.name}</h1>
      <StatusLabel status={p.status} className="shrink-0" />
      {p.stack_hint && <span className="min-w-0 truncate text-fg2" title={p.stack_hint}>{p.stack_hint}</span>}
      <span className="path min-w-0 shrink-[8] truncate" title={p.root_path}>
        {shortPath(p.root_path, home)}
      </span>
      <CopyButton iconOnly text={p.root_path} what="the path" />
      <span className="ml-auto flex min-w-0 flex-wrap items-center gap-2 min-[900px]:shrink-0">
        <OpenIn of={{ kind: "project", id: p.id }} name={p.name} />
        <PauseOrResume project={p} />
      </span>
    </div>
  );
}

/** What needs the user in this project, on every tab. */
function Needs({ project, tab }: { project: Project; tab: string }) {
  const work = useWorkNow(project.workspace_id);
  // The Plan tab shows the plan itself.
  const isShown = (w: Waiting) => tab !== "plan" || w.kind !== "plan";
  const waiting = work.data ? waitingIn(work.data).filter((w) => w.projectId === project.id && isShown(w)) : [];
  return (
    <>
      <OldData title="Could not read what needs you" query={work} />
      <NeedsBand key={project.id} waiting={waiting} />
    </>
  );
}

function TabContent({ tab, walk, project }: { tab: string; walk: string | undefined; project: Project }) {
  if (tab === "overview") return <Overview key={project.id} project={project} />;
  if (tab === "requests") return walk ? <RequestPage key={walk} project={project} /> : <Requests key={project.id} project={project} />;
  if (tab === "docs") return <Docs key={project.id} project={project} />;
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

const tabShapes: Record<string, Shape> = { requests: "list", docs: "split", code: "split", branches: "list", board: "board", graph: "map", budget: "chart", reports: "table", roadmap: "list", settings: "form", library: "split" };

/** A project in grey: its header, the line about git, the tabs, and the open tab. */
function ProjectShape({ tab }: { tab: string }) {
  return (
    <Waits label="Loading project">
      <div className="flex min-w-0 flex-col gap-2">
        <div className="flex h-8 items-center justify-between gap-4"><Skeleton width="280px" height={20} /><Skeleton width="260px" height={32} /></div>
        <GitBarShape />
        <div className="flex h-9 items-center gap-4 border-b border-line">{tabs.map((t) => <Skeleton key={t.name} width="64px" />)}</div>
        {tab === "overview" ? (
          <div className="cols grid-cols-[minmax(0,1.7fr)_minmax(0,1fr)] gap-10 pt-6">
            <div className="flex min-w-0 flex-col gap-3"><Skeleton width="260px" height={16} /><Skeleton height={190} /></div>
            <div className="flex min-w-0 flex-col gap-4"><Skeleton height={40} /><Skeleton height={40} /></div>
          </div>
        ) : (
          <div className="flex min-w-0 flex-col gap-6 pt-6"><Skeleton width="160px" height={32} />{shapes[tabShapes[tab] ?? "text"](6)}</div>
        )}
      </div>
    </Waits>
  );
}

/** A project: its header and tabs. The open tab is in the route. */
export function ProjectScreen() {
  const { id = "", walk, tab = walk ? "requests" : "overview" } = useParams();
  const navigate = useNavigate();
  const project = useProject(id);
  const work = useWorkNow(project.data?.workspace_id ?? "");

  if (project.isError && !project.data) {
    return (
      <ErrorState title="Could not load this project" error={project.error} onRetry={() => project.refetch()} />
    );
  }
  // What needs the user stands above the tabs. When it came later, it would push down what the user is about to click.
  if (!project.data || (work.isPending && work.failureCount + work.errorUpdateCount === 0)) return <ProjectShape tab={tab} />;
  const open = tabs.find((t) => t.views.includes(tab));
  if (!open) return <Navigate to={`/p/${id}`} replace />;

  const p = project.data;
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <Header project={p} />
      <GitBar key={p.id} project={p} isCode={tab === "code"} />
      <Needs project={p} tab={tab} />
      <OfferRulesAbove key={`above ${p.id}`} project={p} />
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
              <div key={walk ?? tab} className="appear min-w-0">
                <TabContent tab={tab} walk={walk} project={p} />
              </div>
            </div>
          ),
        }))}
      />
    </div>
  );
}
