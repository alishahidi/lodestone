import { useState } from "react";
import { Link, useNavigate, useParams, useSearchParams } from "react-router";
import type { Project, Task, TaskStatus } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState } from "@/components/Feedback";
import { Input } from "@/components/Field";
import { Panes } from "@/components/Panes";
import { Segmented } from "@/components/Segmented";
import { Select } from "@/components/Select";
import { StatusLabel } from "@/components/Status";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { useBoards, useProjects } from "@/queries/hooks";
import { Columns, type ProjectBoard } from "../project/board/Columns";
import { Graph } from "../project/graph/Graph";
import { Roadmap } from "../project/roadmap/Roadmap";
import { useTaskMenu } from "../project/task/taskMenu";
import { TaskDrawer } from "../project/task/TaskDrawer";
import { filterBoards } from "./filter";

/** How the tasks are shown. */
const views = { board: "Board", list: "List", order: "Order", time: "Time" } as const;
export type BoardView = keyof typeof views;

/** The address of a view, of one project or of all of them. */
function pathOfView(workspaceId: string, project: Project | undefined, view: BoardView): string {
  if (!project) return `/w/${workspaceId}/board${view === "board" ? "" : `?view=${view}`}`;
  const own = `/p/${project.id}`;
  return { board: `${own}/board`, list: `${own}/board?view=list`, order: `${own}/graph`, time: `${own}/roadmap` }[view];
}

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

/** What needs the user first, then what works, what waits, and what is over. */
const inList: TaskStatus[] = ["needs_human", "failed", "blocked", "with_you", "in_progress", "verifying", "paused", "ready", "todo", "done", "skipped"];
/** So many rows are shown at once. */
const STEP = 100;

function List({ boards, pathOf }: { boards: ProjectBoard[]; pathOf: (task: Task) => string }) {
  const [most, setMost] = useState(STEP);
  const menu = useTaskMenu();
  const all = boards.flatMap(({ project, board }) => board.tasks.map((task) => ({ task, project }))).sort((a, b) => inList.indexOf(a.task.status) - inList.indexOf(b.task.status));
  return (
    <>
      <ul aria-label="Tasks" className="-m-4">
        {all.slice(0, most).map(({ task, project }) => (
          <li key={task.id}>
            <Link {...menu(task, pathOf(task))} to={pathOf(task)} className="li rowbtn px-4">
              <b className="w-16 shrink-0 truncate">{task.key}</b>
              <span dir="auto" className="min-w-0 flex-1 truncate" title={task.title}>{task.title.replaceAll("`", "")}</span>
              {boards.length > 1 && <span dir="auto" className="max-w-40 truncate text-xs text-fg2">{project.name}</span>}
              <StatusLabel status={task.status} className="w-32 shrink-0" />
            </Link>
          </li>
        ))}
      </ul>
      {all.length > most && <Button className="mt-8 self-start" onClick={() => setMost(most + STEP)}>{`Show more, ${all.length - most} are left`}</Button>}
    </>
  );
}

/** The tasks as a place, of one project or of all: in columns, as a list, by what comes first, and by time. One of them is open beside them. */
export function BoardPlace({ workspaceId, project, view = "board" }: { workspaceId: string; project?: Project; view?: BoardView }) {
  const [text, setText] = useState("");
  const [chosen, setChosen] = useState("all");
  const [params] = useSearchParams();
  const navigate = useNavigate();
  const projects = useProjects(workspaceId);
  const every = projects.data?.map((s) => s.project) ?? [];
  const list = project ? [project] : every;
  const reads = useBoards(list.map((p) => p.id));
  const here = pathOfView(workspaceId, project, view);
  const pathOf = ({ id }: Pick<Task, "id">) => `${here}${here.includes("?") ? "&" : "?"}task=${id}`;

  // Only before the first answer. A project that could not be read is "pending" again whenever it is tried again.
  const isFirst = reads.some((r) => r.isPending && r.errorUpdateCount === 0);
  const isWaiting = (!project && !projects.data) || isFirst || (reads.length > 0 && reads.every((r) => r.isPending));
  const boards = list.flatMap((p, i) => (reads[i]?.data ? [{ project: p, board: reads[i].data }] : []));
  const unread = list.flatMap((p, i) => {
    const read = reads[i];
    if (!read || (read.data && !read.isError)) return [];
    return [{ project: p, error: read.error, isOld: Boolean(read.data), isBusy: read.isFetching, retry: () => void read.refetch() }];
  });
  // The chosen project can be deleted, or missing after a reload.
  const only = !project && boards.some((b) => b.project.id === chosen) ? chosen : "all";
  const canFilter = view === "board" || view === "list";
  const shown = filterBoards(boards, { text: canFilter ? text : "", project: only });
  const openId = params.get("task");
  // Also one that the filter hides: it can change while it is open.
  const all = boards.find(({ board }) => board.tasks.some((t) => t.id === openId))?.board.tasks ?? [];
  const open = all.find((t) => t.id === openId);
  const close = () => void navigate(here, { replace: true });
  const choose = (id: string) => {
    const to = every.find((p) => p.id === id);
    if (!project) setChosen(id);
    else void navigate(pathOfView(workspaceId, to, view));
  };

  const content = () => {
    if (!project && projects.isError && !projects.data) return <ErrorState title="Could not load the board" error={projects.error} onRetry={() => projects.refetch()} />;
    if (isWaiting) return <LoadingState as={view === "board" ? "board" : "list"} label="Loading the board" rows={8} />;
    if (boards.length === 0 && unread[0]) return <ErrorState title="Could not load the board" error={unread.find((u) => u.error)?.error} onRetry={() => unread.forEach((u) => u.retry())} />;
    if (countTasks(boards) === 0 && unread.length === 0) {
      return project ? (
        <EmptyState text="No tasks yet. Describe a change and Lodestone splits it into tasks." action={<LinkButton variant="primary" to={`/p/${project.id}`}>Describe a change</LinkButton>} />
      ) : (
        <EmptyState
          text={list.length === 0 ? "No projects in this workspace yet. Add a folder to begin." : "No tasks yet. Describe a change in a project and Lodestone splits it into tasks."}
          action={<LinkButton variant="primary" to={`/w/${workspaceId}/projects`}>Open projects</LinkButton>}
        />
      );
    }
    const some = shown.filter(({ board }) => board.tasks.length > 0);
    return (
      <>
        <UnreadProjects unread={unread} />
        {some.length === 0 ? (
          <EmptyState
            text={countTasks(boards) > 0 ? "No task matches that filter." : "No tasks in the other projects."}
            action={countTasks(boards) > 0 && <Button onClick={() => (setText(""), setChosen("all"))}>Clear the filter</Button>}
          />
        ) : view === "board" ? (
          <Columns boards={shown} pathOf={pathOf} filtered={text.trim() !== ""} someProjects={only !== "all"} />
        ) : view === "list" ? (
          <List key={`${text} ${only}`} boards={some} pathOf={pathOf} />
        ) : (
          some.map(({ project: p }) => (
            <section key={p.id} aria-label={p.name} className="flex min-w-0 flex-col gap-3">
              {some.length > 1 && <h2 dir="auto" className="truncate font-bold" title={p.name}>{p.name}</h2>}
              {view === "order" ? <Graph project={p} pathOf={pathOf} /> : <Roadmap project={p} pathOf={pathOf} />}
            </section>
          ))
        )}
      </>
    );
  };
  return (
    <div className="place">
      <div className="placehead">
        <h1 className="shrink-0 font-bold">Board</h1>
        {!isWaiting && countTasks(boards) > 0 && <span role="status" className="min-w-0 shrink-[999] truncate text-fg2 min-[701px]:max-[1100px]:sr-only">{noteOf(boards, shown)}</span>}
        <span className="ml-auto flex min-w-0 flex-wrap items-center justify-end gap-2">
          {canFilter && <Input className="w-40" type="search" aria-label="Filter tasks" placeholder="Find a task" value={text} onChange={(e) => setText(e.target.value)} />}
          {every.length > 0 && <Select className="w-38" aria-label="Project" value={project?.id ?? only} options={[{ value: "all", label: "All projects" }, ...every.map((p) => ({ value: p.id, label: p.name }))]} onChange={choose} />}
          <Segmented label="How the tasks are shown" value={view} onChange={(to) => void navigate(pathOfView(workspaceId, project, to))} options={(Object.entries(views) as [BoardView, string][]).map(([value, label]) => ({ value, label }))} />
        </span>
      </div>
      <Panes
        name="board"
        main={<div className="scroll flex flex-1 flex-col gap-6 p-4">{content()}</div>}
        mainLabel="Tasks"
        right={open && <TaskDrawer key={open.id} task={open} all={all} onClose={close} />}
        rightLabel="Task"
        rightWidth={460}
        isRightOpen
        hasOwnClose
      />
    </div>
  );
}

const isView = (name: string | null): name is BoardView => name !== null && name in views;

/** The tasks of every project of the workspace. */
export function BoardScreen() {
  const { ws: workspaceId = "" } = useParams();
  const view = useSearchParams()[0].get("view");
  return <BoardPlace key={workspaceId} workspaceId={workspaceId} view={isView(view) ? view : "board"} />;
}

/** The tasks of one project. The order and the time have an address of their own. */
export function Board({ project, tab = "board" }: { project: Project; tab?: string }) {
  const isList = useSearchParams()[0].get("view") === "list";
  return <BoardPlace workspaceId={project.workspace_id} project={project} view={tab === "graph" ? "order" : tab === "roadmap" ? "time" : isList ? "list" : "board"} />;
}
