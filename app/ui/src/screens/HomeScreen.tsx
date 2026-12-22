import { useState, type CSSProperties } from "react";
import { Link, useParams } from "react-router";
import type { ProjectSummary, WorkNow } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { ProgressBar } from "@/components/Meters";
import { PageHeader } from "@/components/PageHeader";
import { Section, SectionEmpty } from "@/components/Section";
import { Segmented, type Segment } from "@/components/Segmented";
import { StatusLabel } from "@/components/Status";
import { formatTokens, formatUsd, percent, plural } from "@/lib/format";
import { useProjects, useWorkNow, useWorkspace } from "@/queries/hooks";
import { NeedsYou, RecentCommits, RunningRow } from "./live/WorkRows";
import { AddProjectDialog } from "./projects/AddProjectDialog";
import { ProjectsTable } from "./projects/ProjectsTable";

type View = "table" | "tiles";

const views: Segment<View>[] = [
  { value: "table", label: "Table", icon: "table" },
  { value: "tiles", label: "Tiles", icon: "tiles" },
];

/** "2 projects running, 1 awaiting approval", or "Nothing running". */
export function homeSummary(projects: ProjectSummary[], work: WorkNow | undefined): string {
  const running = projects.filter((s) => s.project.status === "running").length;
  // A paused project lets its tasks finish.
  const finishing = work?.running.length ?? 0;
  const waiting = work?.plans.length ?? 0;
  const paused = finishing ? `${plural(finishing, "task")} running` : "Nothing running";
  const first = running ? `${plural(running, "project")} running` : paused;
  return waiting ? `${first}, ${waiting} awaiting approval` : first;
}

/** What the workspace has used so far. Limits and gauges join it with budgets. */
function Usage({ projects }: { projects: ProjectSummary[] }) {
  const tokens = projects.reduce((n, s) => n + s.weighted_tokens, 0);
  const cost = projects.reduce((n, s) => n + (s.usage.cost_usd ?? 0), 0);
  return (
    <Section title="Budget">
      <dl>
        <div className="li">
          <dt>Tokens so far</dt>
          <dd className="ml-auto">{formatTokens(tokens)}</dd>
        </div>
        <div className="li">
          <dt>Cost so far</dt>
          <dd className="ml-auto">{formatUsd(cost)}</dd>
        </div>
      </dl>
      <p className="pt-3 text-xs text-fg3">No budget is set.</p>
    </Section>
  );
}

const quietBar = { "--b": "var(--fg3)" } as CSSProperties;

function ProjectTiles({ projects }: { projects: ProjectSummary[] }) {
  return (
    <ul className="grid grid-cols-[repeat(auto-fit,minmax(min(264px,100%),1fr))] gap-x-8">
      {projects.map(({ project: p, tasks_done, tasks_total }) => (
        <li key={p.id} className="min-w-0">
          <Link to={`/p/${p.id}`} className="rowbtn flex min-w-0 flex-col gap-2 py-3">
            <span className="flex min-w-0 items-center gap-2">
              <b className="truncate">{p.name}</b>
              <StatusLabel status={p.status} className="ml-auto" />
            </span>
            <span className="block min-h-4 truncate text-xs text-fg3">{p.stack_hint}</span>
            <span className="flex min-w-0 items-center gap-2" style={quietBar}>
              <ProgressBar value={percent(tasks_done, tasks_total)} label={`${p.name}, tasks done`} className="flex-1" />
              <span>
                {tasks_done}/{tasks_total}
              </span>
            </span>
          </Link>
        </li>
      ))}
    </ul>
  );
}

function HomeContent({ workspaceId, projects }: { workspaceId: string; projects: ProjectSummary[] }) {
  const [view, setView] = useState<View>("table");
  const work = useWorkNow(workspaceId);
  const running = work.data?.running ?? [];
  return (
    <>
      <Section
        title="Running now"
        action={
          running.length > 0 && (
            <LinkButton variant="quiet" to={`/w/${workspaceId}/live`}>
              Open Live
            </LinkButton>
          )
        }
      >
        {/* The projects below stay, also when this cannot be read. */}
        {work.isError && !work.data && <ErrorState title="Could not load what runs" error={work.error} onRetry={() => work.refetch()} />}
        {work.isPending && <LoadingState label="Loading what runs" rows={2} />}
        {work.data && running.length === 0 && (
          <SectionEmpty>Tasks show up here while Claude Code works on them.</SectionEmpty>
        )}
        <ul>
          {running.map((item) => (
            <RunningRow key={item.task.id} item={item} />
          ))}
        </ul>
      </Section>
      <div className="cols grid-cols-[minmax(0,1.25fr)_minmax(0,1fr)_minmax(0,1fr)]">
        <NeedsYou work={work.data} />
        <Usage projects={projects} />
        <RecentCommits items={work.data?.commits} />
      </div>
      <Section
        title="Projects"
        note={projects.length}
        action={<Segmented options={views} value={view} onChange={setView} label="Project list view" />}
      >
        {view === "table" ? (
          <ProjectsTable projects={projects} widths={["13%", "21%", "17%", "19%", "7%", "7%", "7%", "9%"]} />
        ) : (
          <ProjectTiles projects={projects} />
        )}
      </Section>
    </>
  );
}

/** Workspace home: what runs, what needs the user, usage, and every project. */
export function HomeScreen() {
  const { ws: workspaceId = "" } = useParams();
  const workspace = useWorkspace(workspaceId);
  const projects = useProjects(workspaceId);
  const work = useWorkNow(workspaceId);
  const [adding, setAdding] = useState(false);

  const failed = [workspace, projects].find((q) => q.isError);
  if (failed) {
    return <ErrorState title="Could not load this workspace" error={failed.error} onRetry={() => failed.refetch()} />;
  }
  if (!workspace.data || !projects.data) return <LoadingState label="Loading workspace home" rows={8} />;

  const { name } = workspace.data;
  return (
    <>
      {projects.data.length === 0 ? (
        <EmptyState
          text={`${name} has no projects yet. Add a folder to get your first task running.`}
          action={
            <Button variant="primary" onClick={() => setAdding(true)}>
              Add a project
            </Button>
          }
        />
      ) : (
        <>
          <PageHeader title={name} note={homeSummary(projects.data, work.data)}>
            <Button variant="primary" onClick={() => setAdding(true)}>
              <Icon name="plus" />
              Add project
            </Button>
          </PageHeader>
          <HomeContent workspaceId={workspaceId} projects={projects.data} />
        </>
      )}
      {adding && <AddProjectDialog workspaceId={workspaceId} onClose={() => setAdding(false)} />}
    </>
  );
}
