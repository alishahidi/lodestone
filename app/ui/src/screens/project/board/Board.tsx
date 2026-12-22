import { useState, type ReactNode } from "react";
import { useNavigate, useSearchParams } from "react-router";
import type { Board as BoardData, Project, Task, TaskStatus } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState } from "@/components/Feedback";
import { SortableList } from "@/components/SortableList";
import { StatusDot, StatusLabel } from "@/components/Status";
import { useBoard, useMoveTask } from "@/queries/hooks";
import { TaskDrawer } from "../task/TaskDrawer";
import { TaskCard } from "./TaskCard";

/** The columns, and what each says when it is empty. */
const columns: { status: TaskStatus; title: string; empty: string }[] = [
  { status: "todo", title: "To do", empty: "Nothing waits." },
  { status: "ready", title: "Ready", empty: "Nothing is ready." },
  { status: "in_progress", title: "In progress", empty: "Nothing is worked on." },
  { status: "verifying", title: "Verifying", empty: "Nothing is being verified." },
  { status: "needs_human", title: "Needs human", empty: "Nothing needs you." },
  { status: "done", title: "Done", empty: "Nothing is done yet." },
];

/** Rare ones: a narrow rail until it is opened. */
const rails: { status: TaskStatus; title: string; empty: string }[] = [
  { status: "failed", title: "Failed", empty: "Nothing has failed." },
  { status: "blocked", title: "Blocked", empty: "Nothing is blocked." },
  { status: "skipped", title: "Skipped", empty: "Nothing was skipped." },
];

/** Pixels: a column at its narrowest, a closed rail, and the space between them. */
const [WIDE, NARROW, GAP] = [160, 40, 12];

/** How many finished tasks show before the user asks for all. */
const SHOWN_DONE = 5;

/** `over` has the ids of tasks that used far more than planned. */
function Cards({ tasks, over = [] }: { tasks: Task[]; over?: string[] }) {
  return (
    <ul className="flex min-w-0 flex-col gap-2">
      {tasks.map((task) => (
        <li key={task.id} className="min-w-0">
          <TaskCard task={task} overEstimate={over.includes(task.id)} />
        </li>
      ))}
    </ul>
  );
}

/** What is finished, the latest first. */
function DoneCards({ tasks, over }: { tasks: Task[]; over: string[] }) {
  const [all, setAll] = useState(false);
  const latest = tasks.toSorted((a, b) => b.updated_at - a.updated_at);
  return (
    <>
      <Cards tasks={all ? latest : latest.slice(0, SHOWN_DONE)} over={over} />
      {tasks.length > SHOWN_DONE && (
        <Button variant="quiet" aria-expanded={all} onClick={() => setAll(!all)}>
          {all ? "Show fewer" : `Show all ${tasks.length}`}
        </Button>
      )}
    </>
  );
}

/** What waits. Its order can be changed inside each milestone: one milestone is done after the other. */
function TodoCards({ board, tasks }: { board: BoardData; tasks: Task[] }) {
  const move = useMoveTask(tasks[0]?.project_id ?? "");
  const groups = [...board.milestones, null]
    .map((milestone) => ({ milestone, own: tasks.filter((t) => (t.milestone_id ?? null) === (milestone?.id ?? null)) }))
    .filter(({ own }) => own.length > 0);
  return groups.map(({ milestone, own }) => (
    <div key={milestone?.id ?? "none"} className="flex min-w-0 flex-col gap-2">
      {groups.length > 1 && (
        <h3 className="truncate pt-1 text-xs text-fg3" title={milestone?.title}>
          {milestone?.title ?? "Other tasks"}
        </h3>
      )}
      <SortableList
        items={own}
        label={milestone ? `To do in ${milestone.title}` : "To do"}
        getId={(t) => t.id}
        getName={(t) => t.key}
        onMove={move}
        renderItem={(t, describedBy) => <TaskCard task={t} describedBy={describedBy} />}
      />
    </div>
  ));
}

function Column({ status, title, count, children }: { status: TaskStatus; title: ReactNode; count: number; children: ReactNode }) {
  return (
    <section className="bcol" aria-label={typeof title === "string" ? title : undefined}>
      <header className="flex h-8 items-center gap-2">
        <h2>
          <StatusLabel status={status}>{title}</StatusLabel>
        </h2>
        <span className="ml-auto text-fg3">{count}</span>
      </header>
      <div className="flex min-w-0 flex-col gap-2">{children}</div>
    </section>
  );
}

function Rail({ status, title, count, focused, onOpen }: { status: TaskStatus; title: string; count: number; focused: boolean; onOpen: () => void }) {
  return (
    <button type="button" className="rail" autoFocus={focused} title={`Show ${title}`} aria-expanded={false} onClick={onOpen}>
      <StatusDot status={status}>{title}</StatusDot>
      <span>{count}</span>
      <span aria-hidden className="[writing-mode:vertical-rl]">
        {title}
      </span>
    </button>
  );
}

function Columns({ board }: { board: BoardData }) {
  const [open, setOpen] = useState<TaskStatus[]>([]);
  /** The one that was closed last. Its rail takes the focus of "Hide". */
  const [closed, setClosed] = useState<TaskStatus | null>(null);
  const isOpen = (status: TaskStatus) => open.includes(status);
  const widths = [...columns.map(() => WIDE), ...rails.map((r) => (isOpen(r.status) ? WIDE : NARROW))];
  const grid = {
    gridTemplateColumns: widths.map((w) => (w === WIDE ? `minmax(${w}px, 1fr)` : `${w}px`)).join(" "),
    minWidth: widths.reduce((sum, w) => sum + w + GAP, -GAP),
    gap: GAP,
  };
  // A paused task is in the middle of its work, so it stays where it was.
  const columnOf = (task: Task) => (task.status === "paused" ? "in_progress" : task.status);
  const inColumn = (status: TaskStatus) => board.tasks.filter((t) => columnOf(t) === status);
  const quiet = (text: string) => <p className="py-2 text-xs text-fg3">{text}</p>;
  return (
    // Wider than the window: only the board scrolls sideways.
    <div className="scroll pb-2">
      <div className="grid min-h-100" style={grid}>
        {columns.map(({ status, title, empty }) => {
          const tasks = inColumn(status);
          return (
            <Column key={status} status={status} title={title} count={tasks.length}>
              {tasks.length === 0 && quiet(empty)}
              {status === "todo" && <TodoCards board={board} tasks={tasks} />}
              {status === "done" && <DoneCards tasks={tasks} over={board.over_estimate} />}
              {status !== "todo" && status !== "done" && <Cards tasks={tasks} over={board.over_estimate} />}
            </Column>
          );
        })}
        {rails.map(({ status, title, empty }) => {
          const tasks = inColumn(status);
          if (!isOpen(status)) {
            return <Rail key={status} status={status} title={title} count={tasks.length} focused={closed === status} onOpen={() => setOpen([...open, status])} />;
          }
          return (
            <Column key={status} status={status} title={title} count={tasks.length}>
              {tasks.length === 0 && quiet(empty)}
              <Cards tasks={tasks} over={board.over_estimate} />
              <Button variant="quiet" autoFocus onClick={() => {
                setOpen(open.filter((s) => s !== status));
                setClosed(status);
              }}>
                Hide
              </Button>
            </Column>
          );
        })}
      </div>
    </div>
  );
}

/** The project's tasks in columns, one for each status. It follows the work as it goes. */
export function Board({ project }: { project: Project }) {
  const board = useBoard(project.id);
  const [params] = useSearchParams();
  const navigate = useNavigate();
  if (board.isError && !board.data) {
    return <ErrorState title="Could not load the board" error={board.error} onRetry={() => board.refetch()} />;
  }
  if (!board.data) return <LoadingState label="Loading the board" rows={8} />;
  if (board.data.tasks.length === 0) {
    return (
      <EmptyState
        text="No tasks yet. Describe a change and Lodestone splits it into tasks."
        action={
          <LinkButton variant="primary" to={`/p/${project.id}`}>
            Describe a change
          </LinkButton>
        }
      />
    );
  }
  const open = board.data.tasks.find((t) => t.id === params.get("task"));
  return (
    <>
      <Columns board={board.data} />
      {open && (
        <TaskDrawer key={open.id} task={open} all={board.data.tasks} onClose={() => navigate(`/p/${project.id}/board`, { replace: true })} />
      )}
    </>
  );
}
