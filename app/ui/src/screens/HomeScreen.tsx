import { useEffect, useRef, useState, type CSSProperties } from "react";
import { Link, useLocation, useParams } from "react-router";
import type { BudgetRules, BudgetScope, LimitRow, Project, ProjectSummary, WorkNow } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState, Skeleton } from "@/components/Feedback";
import { Waits } from "@/components/Loading";
import { Icon } from "@/components/Icon";
import { Gauge, ProgressBar } from "@/components/Meters";
import { MovingList } from "@/components/MovingList";
import { PageHeader } from "@/components/PageHeader";
import { Section, SectionEmpty } from "@/components/Section";
import { Segmented, type Segment } from "@/components/Segmented";
import { StatusLabel } from "@/components/Status";
import { percent, plural } from "@/lib/format";
import { useProjects, useWorkNow, useWorkspace, useWorkspaceBudget } from "@/queries/hooks";
import { useOpenWalks } from "@/queries/walks";
import { homeKey } from "@/stores/box";
import { usePlanning } from "@/stores/planning";
import { OneBox } from "./box/OneBox";
import { RequestRow } from "./project/request/Requests";
import { useEverywhere } from "./budget/everywhere";
import { ChangeList } from "./changes/ChangeList";
import { LimitNumbers } from "./budget/Limits";
import { NeedsYou, RecentWork, RunningRow } from "./live/WorkRows";
import { AddProjectDialog } from "./projects/AddProjectDialog";
import { ProjectsTable } from "./projects/ProjectsTable";

/** What needs the user, the budget and what finished. In a narrow window the first has the whole width. */
const three = "cols grid-cols-[minmax(0,1.25fr)_minmax(0,1fr)_minmax(0,1fr)] max-[1100px]:grid-cols-2 max-[1100px]:[&>:first-child]:col-span-full";

type View = "table" | "tiles";

const views: Segment<View>[] = [
  { value: "table", label: "Table", icon: "table" },
  { value: "tiles", label: "Tiles", icon: "tiles" },
];

/** "2 projects running, 1 awaiting approval", or "Nothing running". Questions of sessions come first. */
export function homeSummary(projects: ProjectSummary[], work: WorkNow | undefined): string {
  const running = projects.filter((s) => s.project.status === "running").length;
  // A paused project lets its tasks finish.
  const finishing = work?.running.length ?? 0;
  const waiting = work?.plans.length ?? 0;
  const paused = finishing ? `${plural(finishing, "task")} running` : "Nothing running";
  const first = running ? `${plural(running, "project")} running` : paused;
  const asks = work?.asks.length ?? 0;
  const rest = [asks && `${plural(asks, "question")} for you`, waiting && `${waiting} awaiting approval`];
  return [first, ...rest].filter(Boolean).join(", ");
}

/** One limit of the workspace, or what was used where none is set. */
function BudgetLine({ label, row, rules }: { label: string; row: LimitRow; rules: BudgetRules }) {
  return (
    <div className="flex flex-col gap-3 pt-3 pb-4">
      <div className="flex min-w-0 items-center gap-2">
        <span dir="auto" className="truncate">{label}</span>
        <LimitNumbers row={row} className="ml-auto shrink-0" />
      </div>
      {row.limit && <Gauge value={row.limit.percent} marks={rules} label={`${label}, budget used`} />}
    </div>
  );
}

/** What was used today and this month, against the limits. */
function Usage({ workspaceId }: { workspaceId: string }) {
  const budget = useWorkspaceBudget(workspaceId);
  const everywhere = useEverywhere();
  const month = new Date().toLocaleDateString("en", { month: "long" });
  const row = (scope: BudgetScope) => budget.data?.limits.find((l) => l.scope === scope);
  const [today, workspace] = [row("daily"), row("workspace")];
  const rules = budget.data?.rules;
  return (
    <Section
      title="Budget"
      action={
        <LinkButton variant="quiet" to={`/w/${workspaceId}/budget`}>
          Details
        </LinkButton>
      }
    >
      {budget.isError && !budget.data && (
        <ErrorState title="Could not load the budget" error={budget.error} onRetry={() => budget.refetch()} />
      )}
      {budget.isPending && <LoadingState as="list" label="Loading the budget" rows={2} />}
      {rules && today && workspace && (
        <>
          <BudgetLine label={`Today${everywhere}`} row={today} rules={rules} />
          <BudgetLine label={`Workspace, ${month}`} row={workspace} rules={rules} />
          <p className="text-xs text-fg3">
            {today.limit || workspace.limit
              ? `Marks show warn at ${rules.warn_pct}% and pause at ${rules.pause_pct}%.`
              : "No budget is set."}
          </p>
        </>
      )}
    </Section>
  );
}

/** Most projects on Home. The others are on their own screen, which has a filter. */
const MOST_PROJECTS = 20;

const quietBar = { "--b": "var(--fg3)" } as CSSProperties;

function ProjectTiles({ projects }: { projects: ProjectSummary[] }) {
  return (
    <ul className="grid grid-cols-[repeat(auto-fit,minmax(min(264px,100%),1fr))] gap-x-8">
      {projects.map(({ project: p, tasks_done, tasks_total }) => (
        <li key={p.id} className="min-w-0">
          <Link to={`/p/${p.id}`} className="rowbtn flex min-w-0 flex-col gap-2 py-3">
            <span className="flex min-w-0 items-center gap-2">
              <b dir="auto" className="truncate">{p.name}</b>
              <StatusLabel status={p.status} className="ml-auto" />
            </span>
            <span dir="auto" className="block min-h-4 truncate text-xs text-fg3">{p.stack_hint}</span>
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

/** The box in the middle, where every message begins. Whoever comes to write finds the keyboard in it. */
function HomeBox({ workspaceId, projects }: { workspaceId: string; projects: ProjectSummary[] }) {
  const box = useRef<HTMLTextAreaElement>(null);
  const { state, key } = useLocation();
  const { write: writes = false, text } = (state as { write?: boolean; text?: string } | null) ?? {};
  useEffect(() => {
    if (!writes) return;
    const { texts, setText } = usePlanning.getState();
    if (text && !texts[homeKey(workspaceId)]?.trim()) setText(homeKey(workspaceId), text);
    box.current?.focus();
  }, [writes, text, key, workspaceId]);
  const [first, ...others] = projects.toSorted((a, b) => (b.last_activity ?? 0) - (a.last_activity ?? 0)).map((p): Project => p.project);
  if (!first) return null;
  return (
    <div className="mx-auto w-full max-w-[760px] min-w-0">
      <OneBox projects={[first, ...others]} open={null} workspaceId={workspaceId} textKey={homeKey(workspaceId)} inputRef={box} />
    </div>
  );
}

function HomeContent({ workspaceId, projects }: { workspaceId: string; projects: ProjectSummary[] }) {
  const [view, setView] = useState<View>("table");
  const work = useWorkNow(workspaceId);
  const walks = useOpenWalks(workspaceId).data ?? [];
  const working = walks.filter((v) => v.walk.state !== "needs_you");
  const hasMore = projects.length > MOST_PROJECTS;
  const shown = hasMore ? projects.toSorted((a, b) => (b.last_activity ?? 0) - (a.last_activity ?? 0)).slice(0, MOST_PROJECTS) : projects;
  const running = [...(work.data?.running ?? []), ...(work.data?.paused ?? [])];
  return (
    <>
      <HomeBox workspaceId={workspaceId} projects={projects} />
      {working.length > 0 && (
        <Section title="Requests" note={working.length} action={<LinkButton variant="quiet" to={`/w/${workspaceId}/requests`}>All requests</LinkButton>}>
          <ul>{working.slice(0, 5).map((v) => <RequestRow key={v.walk.id} view={v} />)}</ul>
        </Section>
      )}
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
        {work.isPending && <LoadingState as="list" label="Loading what runs" rows={2} />}
        {work.data && running.length === 0 && (
          <SectionEmpty>Tasks show up here while Claude Code works on them.</SectionEmpty>
        )}
        <MovingList ids={running.map((i) => i.task.id)}>
          {running.map((item) => (
            <RunningRow key={item.task.id} item={item} />
          ))}
        </MovingList>
      </Section>
      <div className={three}>
        <NeedsYou work={work.data} walks={walks} isFailed={work.isError} />
        <Usage workspaceId={workspaceId} />
        <RecentWork items={work.data?.commits} isFailed={work.isError} />
      </div>
      <ChangeList workspaceId={workspaceId} projects={projects} />
      <Section
        title="Projects"
        note={hasMore ? `${shown.length} last active of ${projects.length}` : projects.length}
        action={<Segmented options={views} value={view} onChange={setView} label="Project list view" />}
      >
        {view === "table" ? (
          <ProjectsTable projects={shown} widths={["13%", "21%", "17%", "19%", "7%", "7%", "7%", "9%"]} />
        ) : (
          <ProjectTiles projects={shown} />
        )}
        {hasMore && (
          <LinkButton variant="quiet" className="mt-2 self-start" to={`/w/${workspaceId}/projects`}>
            Show all {projects.length} projects
          </LinkButton>
        )}
      </Section>
    </>
  );
}

/** Home in grey: its title, what runs, three columns, and the projects. */
function HomeShape() {
  const part = (rows: number) => (
    <div>
      <div className="flex h-8 items-center border-b border-line"><Skeleton width="96px" /></div>
      {Array.from({ length: rows }, (_, i) => <div key={i} className="li"><Skeleton width={i % 2 ? "55%" : "75%"} /></div>)}
    </div>
  );
  return (
    <Waits label="Loading workspace home">
      <div className="flex h-8 items-center justify-between"><Skeleton width="160px" height={20} /><Skeleton width="240px" height={32} /></div>
      {part(2)}
      <div className={three}>{part(3)}{part(3)}{part(3)}</div>
      {part(6)}
    </Waits>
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
  if (!workspace.data || !projects.data) return <HomeShape />;

  const { name } = workspace.data;
  const severalProjects = projects.data.length > 1;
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
            <Button variant={severalProjects ? "default" : "primary"} onClick={() => setAdding(true)}>
              <Icon name="plus" />
              Add project
            </Button>
            {severalProjects && (
              <LinkButton variant="primary" to={`/w/${workspaceId}/changes/new`}>
                <Icon name="plus" />
                New workspace task
              </LinkButton>
            )}
          </PageHeader>
          <HomeContent workspaceId={workspaceId} projects={projects.data} />
        </>
      )}
      {adding && <AddProjectDialog workspaceId={workspaceId} onClose={() => setAdding(false)} />}
    </>
  );
}
