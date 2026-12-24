import { Link } from "react-router";
import type { Effort, Project, ProjectReport } from "@/bindings";
import { DataTable, type Column } from "@/components/DataTable";
import { EmptyState, ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { Section } from "@/components/Section";
import { formatTokens, plural } from "@/lib/format";
import { costOf, formatTime, isEmpty, isUsed, projectMarkdown, totals } from "./report";
import { taskPath } from "@/lib/tasks";
import { useReport } from "@/queries/hooks";
import { Failures } from "./Failures";
import { useWeek, WeekHeader } from "./WeekHeader";

interface Row {
  id: string;
  key: string;
  title: string;
  isDone: boolean;
  commit: string | null;
  sessions: number | null;
  effort: Effort;
}

const columnsFor = (projectId: string): Column<Row>[] => [
  {
    key: "task",
    header: "Task",
    width: "13%",
    cell: (r) =>
      r.key && (
        <Link to={taskPath({ id: r.id, project_id: projectId })} className="font-bold hover:underline">
          {r.key}
        </Link>
      ),
  },
  {
    key: "what",
    header: "What was done",
    width: "33%",
    cell: (r) => (
      <span className="flex min-w-0 gap-1" title={r.title}>
        <span dir="auto" className="truncate">{r.title}</span>
        {!r.isDone && <span className="shrink-0 text-fg2">(not done)</span>}
      </span>
    ),
  },
  { key: "commit", header: "Commit", width: "12%", cell: (r) => r.commit && <code title={r.commit}>{r.commit.slice(0, 7)}</code> },
  { key: "sessions", header: "Sessions", width: "10%", align: "right", cell: (r) => r.sessions },
  { key: "time", header: "Time", width: "12%", align: "right", cell: (r) => formatTime(r.effort.time) },
  { key: "tokens", header: "Tokens", width: "10%", align: "right", cell: (r) => formatTokens(r.effort.tokens) },
  { key: "cost", header: "Cost", width: "10%", align: "right", cell: (r) => costOf(r.effort) },
];

function Content({ project, report, now }: { project: Project; report: ProjectReport; now: number }) {
  if (isEmpty(report)) return <EmptyState text="Nothing was done in this week." />;
  const all = totals(report);
  const rows: Row[] = [
    ...[...all.done, ...all.open].map((t) => ({ ...t, title: t.title.replaceAll("`", ""), isDone: t.done_at != null, commit: t.commit ?? null, sessions: t.attempts })),
    ...(isUsed(report.other) ? [{ id: "other", key: "", title: "Planning and other work", isDone: true, commit: null, sessions: null, effort: report.other }] : []),
  ];
  return (
    <>
      <DataTable
        label="What was done"
        columns={columnsFor(project.id)}
        rows={rows}
        rowKey={(r) => r.id}
        footer={["Total", `${plural(all.done.length, "task")} done`, plural(all.commits, "commit"), all.sessions, formatTime(all.effort.time), formatTokens(all.effort.tokens), costOf(all.effort)]}
      />
      {report.failures.length > 0 && (
        <Section title="Failures">
          <Failures failures={report.failures} pathOf={(f) => taskPath({ id: f.task_id, project_id: project.id })} now={now} />
        </Section>
      )}
    </>
  );
}

/** What was done in a project, week by week. */
export function ProjectReports({ project }: { project: Project }) {
  const { week, title, now } = useWeek();
  const query = useReport(project.workspace_id, project.id, week);
  const report = query.data?.projects[0];
  return (
    <div className="flex min-w-0 flex-col gap-6">
      <WeekHeader week={week} title={title} now={now} since={project.created_at} markdown={report && !isEmpty(report) ? projectMarkdown(report, title, now) : null} />
      {query.isError && !report && <ErrorState title="Could not load the report" error={query.error} onRetry={() => void query.refetch()} />}
      {query.isPending && <LoadingState as="chart" label="Loading the report" rows={6} />}
      {query.isError && report && <OldData title="Could not read the report again" query={query} />}
      {report && <Content project={project} report={report} now={now} />}
    </div>
  );
}
