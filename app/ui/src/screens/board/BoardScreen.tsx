import { useState } from "react";
import { useNavigate, useParams, useSearchParams } from "react-router";
import type { Project } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState } from "@/components/Feedback";
import { Input } from "@/components/Field";
import { Select } from "@/components/Select";
import { PageHeader } from "@/components/PageHeader";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { taskOnWorkspaceBoard } from "@/lib/tasks";
import { useBoards, useProjects } from "@/queries/hooks";
import { Columns, type ProjectBoard } from "../project/board/Columns";
import { TaskDrawer } from "../project/task/TaskDrawer";
import { filterBoards, type TaskFilter } from "./filter";

/** A project whose tasks could not be read, and why. */
interface Unread {
  project: Project;
  error: unknown;
  /** What was read before still shows. */
  isOld: boolean;
  /** It is read again now. */
  isBusy: boolean;
  retry: () => void;
}

const countTasks = (boards: ProjectBoard[]) => boards.reduce((sum, { board }) => sum + board.tasks.length, 0);

/** "158 tasks in 6 projects", or "3 of 158 tasks". */
function noteOf(all: ProjectBoard[], shown: ProjectBoard[]): string {
  const [total, left] = [countTasks(all), countTasks(shown)];
  if (left < total) return `${left} of ${plural(total, "task")}`;
  return `${plural(total, "task")} in ${plural(all.filter(({ board }) => board.tasks.length > 0).length, "project")}`;
}

function FilterBar({ filter, projects, onChange }: { filter: TaskFilter; projects: Project[]; onChange: (filter: TaskFilter) => void }) {
  return (
    <>
      <Input
        className="w-50"
        aria-label="Filter tasks"
        placeholder="Filter tasks"
        value={filter.text}
        onChange={(e) => onChange({ ...filter, text: e.target.value })}
      />
      <Select className="w-38" aria-label="Project" value={filter.project} options={[{ value: "all", label: "All projects" }, ...projects.map((p) => ({ value: p.id, label: p.name }))]} onChange={(project) => onChange({ ...filter, project })} />
    </>
  );
}

function UnreadProjects({ unread }: { unread: Unread[] }) {
  return unread.map(({ project, error, isOld, isBusy, retry }) => (
    <div key={project.id} role="alert" className="flex min-w-0 flex-wrap items-center gap-2">
      <span className="min-w-0 text-failed [overflow-wrap:anywhere]">
        The tasks of {project.name} {isOld ? "can be old" : "are missing"} here. {error != null && errorMessage(error)}
      </span>
      <Button busy={isBusy} onClick={() => retry()}>Try again</Button>
    </div>
  ));
}

function WorkspaceBoard({ workspaceId, boards, unread }: { workspaceId: string; boards: ProjectBoard[]; unread: Unread[] }) {
  const [filter, setFilter] = useState<TaskFilter>({ text: "", project: "all" });
  const [params] = useSearchParams();
  const navigate = useNavigate();
  // The chosen project can be deleted, or missing after a reload.
  const only = boards.some(({ project }) => project.id === filter.project) ? filter.project : "all";
  const shown = filterBoards(boards, { ...filter, project: only });
  const openId = params.get("task");
  // Also one that the filter hides: it can change while its drawer is open.
  const all = boards.find(({ board }) => board.tasks.some((t) => t.id === openId))?.board.tasks ?? [];
  const open = all.find((t) => t.id === openId);
  return (
    <div className="flex min-w-0 flex-col gap-4">
      <PageHeader title="Board" note={noteOf(boards, shown)} isLive>
        <FilterBar filter={{ ...filter, project: only }} projects={boards.map((b) => b.project)} onChange={setFilter} />
      </PageHeader>
      <UnreadProjects unread={unread} />
      {countTasks(shown) > 0 ? (
        <Columns boards={shown} pathOf={(t) => taskOnWorkspaceBoard(workspaceId, t)} filtered={filter.text.trim() !== ""} someProjects={only !== "all"} />
      ) : (
        <EmptyState
          text={countTasks(boards) > 0 ? "No task matches that filter." : "No tasks in the other projects."}
          action={countTasks(boards) > 0 && <Button onClick={() => setFilter({ text: "", project: "all" })}>Clear the filter</Button>}
        />
      )}
      {open && <TaskDrawer key={open.id} task={open} all={all} onClose={() => navigate(`/w/${workspaceId}/board`, { replace: true })} />}
    </div>
  );
}

/** The tasks of every project of the workspace in one board. It follows the work as it goes. */
export function BoardScreen() {
  const { ws: workspaceId = "" } = useParams();
  const projects = useProjects(workspaceId);
  const list = projects.data?.map((s) => s.project) ?? [];
  const reads = useBoards(list.map((p) => p.id));

  if (projects.isError && !projects.data) {
    return <ErrorState title="Could not load the board" error={projects.error} onRetry={() => projects.refetch()} />;
  }
  // Only before the first answer. A project that could not be read is "pending" again whenever it is tried again.
  const isFirst = reads.some((r) => r.isPending && r.errorUpdateCount === 0);
  if (!projects.data || isFirst || (reads.length > 0 && reads.every((r) => r.isPending))) return <LoadingState page as="board" label="Loading the board" rows={8} />;

  const boards = list.flatMap((project, i) => (reads[i]?.data ? [{ project, board: reads[i].data }] : []));
  const unread = list.flatMap((project, i) => {
    const read = reads[i];
    if (!read || (read.data && !read.isError)) return [];
    return [{ project, error: read.error, isOld: Boolean(read.data), isBusy: read.isFetching, retry: () => void read.refetch() }];
  });
  if (boards.length === 0 && unread[0]) {
    return <ErrorState title="Could not load the board" error={unread.find((u) => u.error)?.error} onRetry={() => unread.forEach((u) => u.retry())} />;
  }
  if (countTasks(boards) === 0 && unread.length === 0) {
    const text = list.length === 0 ? "No projects in this workspace yet. Add a folder to begin." : "No tasks yet. Describe a change in a project and Lodestone splits it into tasks.";
    return (
      <EmptyState
        text={text}
        action={
          <LinkButton variant="primary" to={`/w/${workspaceId}/projects`}>
            Open projects
          </LinkButton>
        }
      />
    );
  }
  return <WorkspaceBoard key={workspaceId} workspaceId={workspaceId} boards={boards} unread={unread} />;
}
