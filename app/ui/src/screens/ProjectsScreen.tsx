import { useDeferredValue, useMemo, useState } from "react";
import { useLocation, useParams, useSearchParams } from "react-router";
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

const nothing: ProjectFilter = { text: "", status: "all", order: "active" };

function filterFrom(params: URLSearchParams): ProjectFilter {
  return {
    text: params.get("text") ?? "",
    status: statuses.find((s) => s === params.get("status")) ?? "all",
    order: (Object.keys(orders) as Order[]).find((o) => o === params.get("order")) ?? "active",
  };
}

/**
 * The filter also stands in the address, so that it is still there when the user comes back from a project. The address
 * changes a moment later, so the fields do not read it while somebody types: what is typed quickly would get lost.
 */
function useFilter(): [ProjectFilter, (filter: ProjectFilter) => void] {
  const [params, setParams] = useSearchParams();
  const { key, state } = useLocation();
  const [filter, setFilter] = useState(() => filterFrom(params));
  // The place in the history where the typing began. An address that comes from it says nothing new.
  const [began, setBegan] = useState(key);
  if (key !== began && (state as { began?: string } | null)?.began !== began) {
    setBegan(key);
    setFilter(filterFrom(params));
  }
  const change = (next: ProjectFilter) => {
    setFilter(next);
    const said = Object.entries(next).filter(([key, value]) => value !== nothing[key as keyof ProjectFilter]);
    try {
      setParams(Object.fromEntries(said), { replace: true, state: { began } });
    } catch {
      // WebKit allows only so many changes in a time, for example while a key is held. The filter works without.
    }
  };
  return [filter, change];
}

/** Every project of a workspace, with a filter and an order. */
export function ProjectsScreen() {
  const { ws: workspaceId = "" } = useParams();
  const projects = useProjects(workspaceId);
  const [filter, setFilter] = useFilter();
  // Typing goes on while a long list is drawn again.
  const text = useDeferredValue(filter.text);
  const { status, order } = filter;
  const shown = useMemo(() => filterProjects(projects.data ?? [], { text, status, order }), [projects.data, text, status, order]);
  const [adding, setAdding] = useState(false);

  if (projects.isError) {
    return (
      <ErrorState title="Could not load projects" error={projects.error} onRetry={() => projects.refetch()} />
    );
  }
  if (!projects.data) return <LoadingState label="Loading projects" rows={8} />;

  const all = projects.data.length;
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
          <PageHeader title="Projects" isLive note={shown.length < all ? `${shown.length} of ${plural(all, "project")}` : plural(all, "project")}>
            <Button variant="primary" onClick={() => setAdding(true)}>
              <Icon name="plus" />
              Add project
            </Button>
          </PageHeader>
          <FilterBar filter={filter} onChange={setFilter} />
          {shown.length > 0 ? (
            <ProjectsTable projects={shown} />
          ) : (
            <div className="flex flex-wrap items-center gap-3">
              <p className="text-fg2">No project matches that filter.</p>
              <Button onClick={() => setFilter(nothing)}>Show all</Button>
            </div>
          )}
        </>
      )}
      {adding && <AddProjectDialog workspaceId={workspaceId} onClose={() => setAdding(false)} />}
    </>
  );
}
