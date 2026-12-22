import { Fragment } from "react";
import { Link, useMatch } from "react-router";
import { Button, LinkButton } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { Gauge } from "@/components/Meters";
import { StatusLabel } from "@/components/Status";
import { formatPercent, formatTokens, formatUsed } from "@/lib/format";
import { useBudgetToday, useProject, useWorkNow, useWorkspaces } from "@/queries/hooks";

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
  const projects = useMatch("/w/:ws/projects");
  const live = useMatch("/w/:ws/live");
  const budget = useMatch("/w/:ws/budget");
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
  if (projects) return [ws, { label: "Projects" }];
  if (live) return [ws, { label: "Live" }];
  if (budget) return [ws, { label: "Budget" }];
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
      ? `${formatTokens(today.used)} tokens today. No daily budget is set.`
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

/**
 * The bar above every screen. Search and the notification tray arrive with their phases; until then search and
 * Pause all are disabled.
 */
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
      <Button disabled title="Not available yet. Pause a project on its own page.">
        <Icon name="pause" />
        Pause all
      </Button>
    </header>
  );
}
