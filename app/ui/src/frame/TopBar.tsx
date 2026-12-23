import { Fragment } from "react";
import { Link, useMatch } from "react-router";
import { Button, LinkButton } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { Gauge } from "@/components/Meters";
import { StatusLabel } from "@/components/Status";
import { formatPercent, formatTokens, formatUsed, plural } from "@/lib/format";
import { useAllWork, useBudgetToday, useChangeAllWork, useHealth, useProject, useWorkNow, useWorkspaces } from "@/queries/hooks";

/** One step of the breadcrumb; the last one has no link. */
export interface Crumb {
  label: string;
  to?: string;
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
function useCrumbs(workspaceId: string | null): Crumb[] {
  const page = useMatch("/:page")?.params.page;
  const home = useMatch("/w/:ws");
  const change = useMatch("/w/:ws/changes/:change");
  const projects = useMatch("/w/:ws/projects");
  const live = useMatch("/w/:ws/live");
  const board = useMatch("/w/:ws/board");
  const links = useMatch("/w/:ws/links");
  const budget = useMatch("/w/:ws/budget");
  const reports = useMatch("/w/:ws/reports");
  const inbox = useMatch("/w/:ws/inbox/*");
  const library = useMatch("/w/:ws/library/:tab?");
  const projectMatch = useMatch("/p/:id/:tab?");
  const projectId = projectMatch?.params.id ?? "";
  const project = useProject(projectId, { enabled: Boolean(projectId) });
  const workspace = useWorkspaces().data?.find((w) => w.id === workspaceId);
  const ws: Crumb = { label: workspace?.name ?? "Workspaces", to: "/workspaces" };

  if (projectMatch) {
    const name = project.data?.name ?? "Project";
    return [ws, { label: name, to: `/p/${projectId}` }, { label: title(projectMatch.params.tab ?? "overview") }];
  }
  if (home) return [ws, { label: "Home" }];
  if (change) return [ws, { label: "Home", to: `/w/${workspaceId}` }, { label: change.params.change === "new" ? "New workspace task" : "Workspace task" }];
  if (projects) return [ws, { label: "Projects" }];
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
              <b className="truncate" aria-current={last ? "page" : undefined}>
                {c.label}
              </b>
            ) : (
              <Link to={c.to} className="truncate hover:text-fg">
                {c.label}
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
  const busy = change.isPending || missing || (running === 0 && !paused && !finishing);
  return (
    <Button
      // Not `disabled`: that would lose the focus.
      aria-disabled={busy}
      title={running > 0 || finishing ? runs : paused ? goesOn : "Nothing is running"}
      onClick={() => busy || change.mutate(paused ? "resume" : "pause")}
    >
      <Icon name={paused ? "play" : "pause"} />
      {paused ? "Resume all" : "Pause all"}
    </Button>
  );
}

/** The bar above every screen. Search and the notification tray arrive with their phases; until then search is disabled. */
export function TopBar({ workspaceId }: { workspaceId: string | null }) {
  const crumbs = useCrumbs(workspaceId);
  return (
    <header className="topbar">
      <Breadcrumb crumbs={crumbs} />
      <Button disabled className="text-fg2" aria-label="Search or run" title="Search is not available yet">
        <Icon name="search" />
        <span className="hide-sm">Search or run</span>
      </Button>
      {workspaceId && <RunningCount workspaceId={workspaceId} />}
      <DailyBudget workspaceId={workspaceId} />
      <PauseAll workspaceId={workspaceId} />
    </header>
  );
}
