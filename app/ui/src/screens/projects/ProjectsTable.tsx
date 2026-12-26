import { Link } from "react-router";
import type { ProjectSummary } from "@/bindings";
import { DataTable, type Column } from "@/components/DataTable";
import { StatusLabel } from "@/components/Status";
import { formatAge, formatMillions, formatUsd } from "@/lib/format";
import { shortPath } from "@/lib/path";
import { useHomeDir } from "@/queries/hooks";
import { useProjectMenu } from "./projectMenu";

/** Widths of the eight columns, in order. They differ a little between Home and Projects. */
type Widths = [string, string, string, string, string, string, string, string];

const defaultWidths: Widths = ["16%", "21%", "14%", "19%", "7%", "7%", "7%", "9%"];

function columns(home: string | null, w: Widths): Column<ProjectSummary>[] {
  return [
    {
      key: "name",
      header: "Project",
      width: w[0],
      cell: ({ project: p }) => (
        <Link to={`/p/${p.id}`} title={p.name}>
          <b>{p.name}</b>
        </Link>
      ),
    },
    {
      key: "folder",
      header: "Folder",
      width: w[1],
      cell: ({ project: p }) => (
        <span className="text-fg2" title={p.root_path}>
          {shortPath(p.root_path, home)}
        </span>
      ),
    },
    {
      key: "stack",
      header: "Stack",
      width: w[2],
      cell: ({ project: p }) => (
        <span className="text-fg2" title={p.stack_hint || undefined}>
          {p.stack_hint}
        </span>
      ),
    },
    { key: "status", header: "Status", width: w[3], cell: ({ project: p }) => <StatusLabel status={p.status} /> },
    { key: "tasks", header: "Tasks", width: w[4], align: "right", cell: (s) => `${s.tasks_done}/${s.tasks_total}` },
    { key: "tokens", header: "Tokens", width: w[5], align: "right", cell: (s) => formatMillions(s.weighted_tokens) },
    { key: "cost", header: "Cost", width: w[6], align: "right", cell: (s) => formatUsd(s.usage.cost_usd ?? 0) },
    {
      key: "active",
      header: "Active",
      width: w[7],
      align: "right",
      cell: (s) => <span className="text-fg2">{s.last_activity ? formatAge(s.last_activity) : "never"}</span>,
    },
  ];
}

/** Projects with their folder, status, progress, usage and last activity. */
export function ProjectsTable({ projects, widths = defaultWidths }: { projects: ProjectSummary[]; widths?: Widths }) {
  const home = useHomeDir();
  const menu = useProjectMenu();
  return <DataTable label="Projects" rowProps={(s) => menu(s.project)} columns={columns(home, widths)} rows={projects} rowKey={(s) => s.project.id} />;
}
