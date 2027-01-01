import { Link, useParams } from "react-router";
import type { ProjectReport, WorkReport } from "@/bindings";
import { Place } from "@/components/Place";
import { DataTable, type Column } from "@/components/DataTable";
import { EmptyState, ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { Section } from "@/components/Section";
import { formatTokens, plural } from "@/lib/format";
import { costOf, finished, formatTime, isEmpty, isUsed, totals, workspaceMarkdown, workspaceTotals } from "./report";
import { taskOnWorkspaceBoard } from "@/lib/tasks";
import { weekName, type Week } from "@/lib/week";
import { useReport, useWorkspaces } from "@/queries/hooks";
import { Failures } from "./Failures";
import { useWeek, WeekHeader } from "./WeekHeader";

type Row = ProjectReport & { all: ReturnType<typeof totals>; isOther?: boolean };

const columnsFor = (week: Week): Column<Row>[] => [
  {
    key: "project",
    header: "Project",
    width: "20%",
    cell: (r) =>
      r.isOther ? (
        <span title="The Inbox, plans of workspace tasks, and deleted projects">{r.name}</span>
      ) : (
        <Link to={`/p/${r.project_id}/reports?week=${weekName(week)}`} className="block truncate py-0.5 font-bold hover:underline" title={r.name}>
          {r.name}
        </Link>
      ),
  },
  {
    key: "finished",
    header: "Finished",
    width: "32%",
    cell: (r) => (
      <span dir="auto" className="block truncate" title={r.all.done.map((t) => t.title.replaceAll("`", "")).join("\n")}>
        {finished(r.all.done)}
      </span>
    ),
  },
  { key: "tasks", header: "Tasks", width: "9%", align: "right", cell: (r) => !r.isOther && r.all.done.length },
  { key: "commits", header: "Commits", width: "10%", align: "right", cell: (r) => !r.isOther && r.all.commits },
  { key: "tokens", header: "Tokens", width: "10%", align: "right", cell: (r) => formatTokens(r.all.effort.tokens) },
  { key: "cost", header: "Cost", width: "10%", align: "right", cell: (r) => costOf(r.all.effort) },
  { key: "failed", header: "Failed", width: "9%", align: "right", cell: (r) => !r.isOther && r.all.failed },
];

function Content({ report, week, workspaceId, now }: { report: WorkReport; week: Week; workspaceId: string; now: number }) {
  const busy = report.projects.filter((p) => !isEmpty(p));
  if (busy.length === 0 && !isUsed(report.other)) return <EmptyState text="Nothing was done in this week." />;
  const all = workspaceTotals(report);
  const nothing = { tasks: [], failures: [], other: report.other };
  const rows: Row[] = [
    ...busy.map((p) => ({ ...p, all: totals(p) })),
    ...(isUsed(report.other) ? [{ project_id: "", name: "Other work", isOther: true, ...nothing, all: totals({ project_id: "", name: "", ...nothing }) }] : []),
  ];
  const time = formatTime(all.effort.time);
  return (
    <>
      <p className="max-w-190 text-base">
        Claude Code finished <b>{plural(all.done, "task")}</b> and made <b>{plural(all.commits, "commit")}</b> in {plural(all.active, "project")}, for{" "}
        <b>{formatTokens(all.effort.tokens)} tokens</b>, about <b>{costOf(all.effort)}</b>.{time && ` Its sessions took ${time}.`}
      </p>
      <DataTable
        label="What was done in each project"
        columns={columnsFor(week)}
        rows={rows}
        rowKey={(r) => r.project_id || "other"}
        footer={["Total", "", all.done, all.commits, formatTokens(all.effort.tokens), costOf(all.effort), all.failures.length]}
      />
      {all.failures.length > 0 && (
        <Section title="Why sessions failed">
          <Failures failures={all.failures} pathOf={(f) => taskOnWorkspaceBoard(workspaceId, { id: f.task_id })} now={now} />
        </Section>
      )}
    </>
  );
}

/** What was done in a workspace, week by week. */
export function ReportsScreen() {
  const { ws = "" } = useParams();
  const { week, title, now } = useWeek();
  const workspace = useWorkspaces().data?.find((w) => w.id === ws);
  const query = useReport(ws, null, week);
  const report = query.data;
  const hasSome = report && (isUsed(report.other) || report.projects.some((p) => !isEmpty(p)));
  return (
    <Place title="Reports" actions={<WeekHeader week={week} title={title} now={now} since={workspace?.created_at ?? 0} markdown={hasSome ? workspaceMarkdown(report, workspace?.name ?? "Workspace", title, now) : null} />}>
      {query.isError && !report && <ErrorState title="Could not load the report" error={query.error} onRetry={() => void query.refetch()} />}
      {query.isPending && <LoadingState as="chart" label="Loading the report" rows={6} />}
      {query.isError && report && <OldData title="Could not read the report again" query={query} />}
      {report && <Content report={report} week={week} workspaceId={ws} now={now} />}
    </Place>
  );
}
