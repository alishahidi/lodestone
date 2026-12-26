import { Fragment, useEffect, useState } from "react";
import { Link, useMatch } from "react-router";
import { Button, LinkButton } from "@/components/Button";
import { Skeleton } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { Gauge } from "@/components/Meters";
import { StatusLabel } from "@/components/Status";
import { formatPercent, formatTokens, formatUsed, plural } from "@/lib/format";
import { useAllWork, useBudgetToday, useChangeAllWork, useHealth, useProject, useWorkNow, useWorkspaces } from "@/queries/hooks";
import { useLate } from "@/lib/useLate";
import { hasDialog } from "./hasDialog";
import { Palette } from "./Palette";
import { Tray } from "./Tray";

/** One step of the breadcrumb; the last one has no link. */
export interface Crumb {
  label: string;
  to?: string;
  /** Its name is not known yet. */
  waits?: boolean;
}

const pages: Record<string, string> = {
  workspaces: "All workspaces",
  setup: "Setup",
  settings: "Settings",
  debug: "Debug",
};

/** "overview" → "Overview". */
function title(word: string): string {
  return word.charAt(0).toUpperCase() + word.slice(1);
}

/** Breadcrumb steps for the current route: workspace / project / page. */
function useCrumbs(workspaceId: string | null, isFinding: boolean): Crumb[] {
  const page = useMatch("/:page")?.params.page;
  const home = useMatch("/w/:ws");
  const change = useMatch("/w/:ws/changes/:change");
  const projects = useMatch("/w/:ws/projects");
  const requests = useMatch("/w/:ws/requests");
  const live = useMatch("/w/:ws/live");
  const board = useMatch("/w/:ws/board");
  const links = useMatch("/w/:ws/links");
  const budget = useMatch("/w/:ws/budget");
  const reports = useMatch("/w/:ws/reports");
  const inbox = useMatch("/w/:ws/inbox/*");
  const library = useMatch("/w/:ws/library/:tab?");
  const request = useMatch("/p/:id/request/:walk");
  const projectTab = useMatch("/p/:id/:tab?");
  const projectMatch = request ?? projectTab;
  const projectId = projectMatch?.params.id ?? "";
  const project = useProject(projectId, { enabled: Boolean(projectId) });
  const workspaces = useWorkspaces();
  const workspace = workspaces.data?.find((w) => w.id === workspaceId);
  const ws: Crumb = { label: workspace?.name ?? "Workspaces", to: "/workspaces", waits: isFinding || (workspaceId !== null && workspaces.isPending) };

  if (projectMatch) {
    const name = project.data?.name ?? "Project";
    const own: Crumb[] = [ws, { label: name, to: `/p/${projectId}`, waits: project.isPending }];
    if (request) return [...own, { label: "Requests", to: `/p/${projectId}/requests` }, { label: "Request" }];
    return [...own, { label: projectTab?.params.tab === "docs" ? "Documents" : title(projectTab?.params.tab ?? "overview") }];
  }
  if (home) return [ws, { label: "Home" }];
  if (change) return [ws, { label: "Home", to: `/w/${workspaceId}` }, { label: change.params.change === "new" ? "New workspace task" : "Workspace task" }];
  if (projects) return [ws, { label: "Projects" }];
  if (requests) return [ws, { label: "Requests" }];
  if (live) return [ws, { label: "Live" }];
  if (board) return [ws, { label: "Board" }];
  if (inbox) return [ws, { label: "Inbox", to: `/w/${workspaceId}/inbox` }, ...(inbox.params["*"] ? [{ label: "Review" }] : [])];
  if (library) return [ws, { label: "Library" }];
  if (links) return [ws, { label: "Links" }];
  if (budget) return [ws, { label: "Budget" }];
  if (reports) return [ws, { label: "Reports" }];
  if (page && pages[page]) return workspace ? [ws, { label: pages[page] }] : [{ label: pages[page] }];
  return [ws];
}

/** Grey, in the place of a name that is not known yet. `children` is for a screen reader. */
function Unnamed({ children }: { children: string }) {
  const isLate = useLate();
  return (
    <>
      <span className="sr-only">{children}</span>
      <Skeleton width="80px" className={isLate ? undefined : "invisible"} />
    </>
  );
}

function Breadcrumb({ crumbs }: { crumbs: Crumb[] }) {
  return (
    <nav className="crumb" aria-label="Breadcrumb">
      {crumbs.map((c, i) => {
        const last = i === crumbs.length - 1;
        return (
          <Fragment key={i}>
            {i > 0 && (
              <span aria-hidden className="text-fg3">
                /
              </span>
            )}
            {last || !c.to ? (
              <b dir="auto" className="truncate" aria-current={last ? "page" : undefined}>
                {c.label}
              </b>
            ) : (
              <Link to={c.to} className="truncate hover:text-fg">
                {c.waits ? <Unnamed>{c.label}</Unnamed> : c.label}
              </Link>
            )}
          </Fragment>
        );
      })}
    </nav>
  );
}

/** How many tasks run in the workspace. Nothing when none does. */
function RunningCount({ workspaceId }: { workspaceId: string }) {
  const count = useWorkNow(workspaceId).data?.running.length ?? 0;
  if (count === 0) return null;
  return (
    <LinkButton variant="quiet" to={`/w/${workspaceId}/live`}>
      <StatusLabel status="running">{`${count} running`}</StatusLabel>
    </LinkButton>
  );
}

/** How much of the daily limit is used. It opens the workspace's budget. */
function DailyBudget({ workspaceId }: { workspaceId: string | null }) {
  const { data: today, isError } = useBudgetToday();
  if (!today && !isError) return null;
  const limit = today?.limit;
  // An empty gauge would say that nothing is used.
  const word = limit ? formatPercent(limit.percent) : today ? "no budget" : "budget unknown";
  const title = limit
    ? `${formatUsed(limit.used)} of ${formatTokens(limit.limit)} tokens today`
    : today
      ? `${formatUsed(today.used)} tokens today. No daily budget is set.`
      : "The budget could not be read.";
  const content = (
    <>
      {limit && <Gauge value={limit.percent} marks={today.rules} label="Daily budget used" className="w-18" />}
      <span>{word}</span>
    </>
  );
  if (!workspaceId) {
    return (
      <span className="flex h-8 items-center gap-2 px-3 text-fg2" title={title}>
        {content}
      </span>
    );
  }
  return (
    <LinkButton
      variant="quiet"
      to={`/w/${workspaceId}/budget`}
      title={title}
      aria-label={limit ? `Daily budget, ${word} used` : word}
    >
      {content}
    </LinkButton>
  );
}

/** Pauses what runs in all workspaces, or goes on with it. One button for both, so the keyboard stays on it. */
function PauseAll({ workspaceId }: { workspaceId: string | null }) {
  const { data: all } = useAllWork();
  const work = useWorkNow(workspaceId ?? "");
  const change = useChangeAllWork();
  const claudeMissing = useHealth().data?.claude.found === false;
  const running = all?.running ?? 0;
  const paused = running === 0 && (all?.paused ?? 0) > 0;
  // Tasks finish also in a project that is paused already, and can pause after their step.
  const finishing = !paused && (work.data?.running.length ?? 0) > 0;
  const missing = paused && claudeMissing;
  const count = running > 0 ? `${plural(running, "project")} ${running === 1 ? "runs" : "run"}, in all workspaces. ` : "";
  const runs = `${count}Each task finishes its step first.`;
  const goesOn = missing ? "Claude Code is not found" : `Goes on with ${plural(all?.paused ?? 0, "project")}`;
  const word = paused ? "Resume all" : "Pause all";
  const cannot = missing || (running === 0 && !paused && !finishing);
  return (
    <Button
      // Not `disabled`: that would lose the focus.
      busy={change.isPending}
      aria-disabled={cannot}
      aria-label={word}
      title={running > 0 || finishing ? runs : paused ? goesOn : "Nothing is running"}
      onClick={() => cannot || change.mutate(paused ? "resume" : "pause")}
    >
      <Icon name={paused ? "play" : "pause"} />
      <span className="hide-xs">{word}</span>
    </Button>
  );
}

const isMac = /Mac/.test(navigator.userAgent);

/** Finds and runs everything. Ctrl+K opens it from any screen. */
function SearchButton({ workspaceId }: { workspaceId: string | null }) {
  const [open, setOpen] = useState(false);
  const projectId = useMatch("/p/:id/*")?.params.id ?? null;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey || e.key.toLowerCase() !== "k") return;
      e.preventDefault();
      setOpen((is) => (is ? false : !hasDialog()));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  return (
    <>
      <Button className="text-fg2" aria-label="Search or run" aria-keyshortcuts="Control+K" title="Search or run" onClick={() => setOpen(true)}>
        <Icon name="search" />
        <span className="hide-sm">Search or run</span>
        <kbd className="kbd hide-sm">{isMac ? "⌘K" : "Ctrl K"}</kbd>
      </Button>
      <Palette open={open} onOpenChange={setOpen} workspaceId={workspaceId} projectId={projectId} />
    </>
  );
}

/** The bar above every screen. */
export function TopBar({ workspaceId, isFinding }: { workspaceId: string | null; isFinding: boolean }) {
  const crumbs = useCrumbs(workspaceId, isFinding);
  return (
    <header className="topbar">
      <Breadcrumb crumbs={crumbs} />
      <SearchButton workspaceId={workspaceId} />
      {workspaceId && <RunningCount workspaceId={workspaceId} />}
      <DailyBudget workspaceId={workspaceId} />
      <PauseAll workspaceId={workspaceId} />
      <Tray workspaceId={workspaceId} />
    </header>
  );
}
