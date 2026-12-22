import { useState } from "react";
import { useParams } from "react-router";
import type { ProjectStatus, ProjectSummary } from "@/bindings";
import { Button } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState } from "@/components/Feedback";
import { Input, Select } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { PageHeader } from "@/components/PageHeader";
import { statusWord } from "@/components/Status";
import { plural } from "@/lib/format";
import { useProjects } from "@/queries/hooks";
import { AddProjectDialog } from "./projects/AddProjectDialog";
import { ProjectsTable } from "./projects/ProjectsTable";

const statuses: ProjectStatus[] = [
  "draft",
  "planning",
  "awaiting_approval",
  "running",
  "paused",
  "completed",
  "archived",
];

const orders = {
  active: { label: "Last active", compare: (a, b) => (b.last_activity ?? 0) - (a.last_activity ?? 0) },
  name: { label: "Name", compare: (a, b) => a.project.name.localeCompare(b.project.name) },
  tokens: { label: "Most tokens", compare: (a, b) => b.weighted_tokens - a.weighted_tokens },
} satisfies Record<string, { label: string; compare: (a: ProjectSummary, b: ProjectSummary) => number }>;

type Order = keyof typeof orders;

/** What the user picked above the table. */
export interface ProjectFilter {
  text: string;
  status: ProjectStatus | "all";
  order: Order;
}

/** Projects that match the filter, in the chosen order. */
export function filterProjects(projects: ProjectSummary[], { text, status, order }: ProjectFilter): ProjectSummary[] {
  const needle = text.trim().toLowerCase();
  return projects
    .filter(({ project: p }) => status === "all" || p.status === status)
    .filter(({ project: p }) => `${p.name} ${p.stack_hint}`.toLowerCase().includes(needle))
    .sort(orders[order].compare);
}

function FilterBar({ filter, onChange }: { filter: ProjectFilter; onChange: (filter: ProjectFilter) => void }) {
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-2">
      <Input
        className="max-w-80"
        aria-label="Filter projects"
        placeholder="Filter by name or stack"
        value={filter.text}
        onChange={(e) => onChange({ ...filter, text: e.target.value })}
      />
      <Select
        className="w-42"
        aria-label="Status"
        value={filter.status}
        onChange={(e) => onChange({ ...filter, status: e.target.value as ProjectFilter["status"] })}
      >
        <option value="all">Any status</option>
        {statuses.map((s) => (
          <option key={s} value={s}>
            {statusWord[s]}
          </option>
        ))}
      </Select>
      <Select
        className="w-42"
        aria-label="Sort"
        value={filter.order}
        onChange={(e) => onChange({ ...filter, order: e.target.value as Order })}
      >
        {Object.entries(orders).map(([value, o]) => (
          <option key={value} value={value}>
            {o.label}
          </option>
        ))}
      </Select>
    </div>
  );
}

/** Every project of a workspace, with a filter and an order. */
export function ProjectsScreen() {
  const { ws: workspaceId = "" } = useParams();
  const projects = useProjects(workspaceId);
  const [filter, setFilter] = useState<ProjectFilter>({ text: "", status: "all", order: "active" });
  const [adding, setAdding] = useState(false);

  if (projects.isError) {
    return (
      <ErrorState title="Could not load projects" error={projects.error} onRetry={() => projects.refetch()} />
    );
  }
  if (!projects.data) return <LoadingState label="Loading projects" rows={8} />;

  const shown = filterProjects(projects.data, filter);
  return (
    <>
      {projects.data.length === 0 ? (
        <EmptyState
          text="No projects in this workspace yet. Add a folder to begin."
          action={
            <Button variant="primary" onClick={() => setAdding(true)}>
              Add a project
            </Button>
          }
        />
      ) : (
        <>
          <PageHeader title="Projects" note={plural(shown.length, "project")}>
            <Button variant="primary" onClick={() => setAdding(true)}>
              <Icon name="plus" />
              Add project
            </Button>
          </PageHeader>
          <FilterBar filter={filter} onChange={setFilter} />
          {shown.length > 0 ? (
            <ProjectsTable projects={shown} />
          ) : (
            <p className="text-fg2">No project matches that filter.</p>
          )}
        </>
      )}
      {adding && <AddProjectDialog workspaceId={workspaceId} onClose={() => setAdding(false)} />}
    </>
  );
}
