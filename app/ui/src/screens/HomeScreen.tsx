import { useState, type CSSProperties } from "react";
import { Link, useParams } from "react-router";
import type { ProjectSummary } from "@/bindings";
import { Button } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { ProgressBar } from "@/components/Meters";
import { PageHeader } from "@/components/PageHeader";
import { Section, SectionEmpty } from "@/components/Section";
import { Segmented, type Segment } from "@/components/Segmented";
import { StatusLabel } from "@/components/Status";
import { formatTokens, formatUsd, percent, plural } from "@/lib/format";
import { useProjects, useWorkspace } from "@/queries/hooks";
import { AddProjectDialog } from "./projects/AddProjectDialog";
import { ProjectsTable } from "./projects/ProjectsTable";

type View = "table" | "tiles";

const views: Segment<View>[] = [
  { value: "table", label: "Table", icon: "table" },
  { value: "tiles", label: "Tiles", icon: "tiles" },
];

/** "2 projects running, 1 awaiting approval", or "Nothing running". */
export function homeSummary(projects: ProjectSummary[]): string {
  const count = (status: string) => projects.filter((s) => s.project.status === status).length;
  const running = count("running");
  const waiting = count("awaiting_approval");
  const first = running ? `${plural(running, "project")} running` : "Nothing running";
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

function HomeContent({ projects }: { projects: ProjectSummary[] }) {
  const [view, setView] = useState<View>("table");
  return (
    <>
      <Section title="Running now">
        <SectionEmpty>Tasks show up here while Claude Code works on them.</SectionEmpty>
      </Section>
      <div className="cols grid-cols-[minmax(0,1.25fr)_minmax(0,1fr)_minmax(0,1fr)]">
        <Section title="Needs you">
          <SectionEmpty>Questions, approvals and failed tasks will wait for you here.</SectionEmpty>
        </Section>
        <Usage projects={projects} />
        <Section title="Recent commits">
          <SectionEmpty>Commits from finished tasks will be listed here.</SectionEmpty>
        </Section>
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
          <PageHeader title={name} note={homeSummary(projects.data)}>
            <Button variant="primary" onClick={() => setAdding(true)}>
              <Icon name="plus" />
              Add project
            </Button>
          </PageHeader>
          <HomeContent projects={projects.data} />
        </>
      )}
      {adding && <AddProjectDialog workspaceId={workspaceId} onClose={() => setAdding(false)} />}
    </>
  );
}
