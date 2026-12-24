import { useRef, useState, type ReactNode } from "react";
import type { Board, Milestone, Project, Task, TaskStatus } from "@/bindings";
import { Button } from "@/components/Button";
import { Moves } from "@/components/Moves";
import { SortableList } from "@/components/SortableList";
import { StatusDot, StatusLabel } from "@/components/Status";
import { useMoveTask } from "@/queries/hooks";
import { TaskCard } from "./TaskCard";

/** The board of one project. */
export interface ProjectBoard {
  project: Project;
  board: Board;
}

/** How the cards of a board look and behave. */
interface CardRules {
  /** Where a card leads. */
  pathOf: (task: Task) => string;
  /** The ids of tasks that used far more than planned. */
  over: string[];
}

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
const [WIDE, NARROW, GAP] = [130, 40, 12];

/** How many finished tasks show before the user asks for all. */
const SHOWN_DONE = 5;

function Cards({ tasks, pathOf, over }: { tasks: Task[] } & CardRules) {
  return (
    <ul className="flex min-w-0 flex-col gap-2">
      {tasks.map((task) => (
        <li key={task.id} data-move={task.id} className="min-w-0">
          <TaskCard task={task} to={pathOf(task)} overEstimate={over.includes(task.id)} />
        </li>
      ))}
    </ul>
  );
}

/** What is finished, the latest first. */
function DoneCards({ tasks, ...rules }: { tasks: Task[] } & CardRules) {
  const [all, setAll] = useState(false);
  const latest = tasks.toSorted((a, b) => b.updated_at - a.updated_at);
  return (
    <>
      <Cards tasks={all ? latest : latest.slice(0, SHOWN_DONE)} {...rules} />
      {tasks.length > SHOWN_DONE && (
        <Button variant="quiet" aria-expanded={all} onClick={() => setAll(!all)}>
          {all ? "Show fewer" : `Show all ${tasks.length}`}
        </Button>
      )}
    </>
  );
}

/** The waiting tasks of one milestone, or those of a project without one. */
interface Group {
  project: Project;
  milestone: Milestone | null;
  tasks: Task[];
}

/** The groups of a project, in the order in which they are worked on. */
function groupsOf({ project, board }: ProjectBoard): Group[] {
  const waiting = board.tasks.filter((t) => t.status === "todo");
  return [...board.milestones, null]
    .map((milestone) => ({ project, milestone, tasks: waiting.filter((t) => (t.milestone_id ?? null) === (milestone?.id ?? null)) }))
    .filter(({ tasks }) => tasks.length > 0);
}

/** One group, whose order the user can change. */
function SortableGroup({ group, label, pathOf }: { group: Group; label: string; pathOf: CardRules["pathOf"] }) {
  const move = useMoveTask(group.project.id);
  return (
    <SortableList
      items={group.tasks}
      label={label}
      getId={(t) => t.id}
      getName={(t) => t.key}
      onMove={move}
      renderItem={(t, describedBy) => <TaskCard task={t} to={pathOf(t)} describedBy={describedBy} />}
    />
  );
}

/** What waits. Its order can be changed inside each milestone: one milestone is done after the other. */
function TodoCards({ boards, filtered, ...rules }: { boards: ProjectBoard[]; filtered: boolean } & CardRules) {
  const groups = boards.flatMap(groupsOf);
  return groups.map((group) => {
    const { project, milestone } = group;
    const names = [boards.length > 1 && project.name, milestone?.title].filter(Boolean).join(", ");
    return (
      <div key={`${project.id} ${milestone?.id}`} className="flex min-w-0 flex-col gap-2">
        {groups.length > 1 && (
          <h3 dir="auto" className="truncate pt-1 text-xs text-fg3" title={names || undefined}>
            {names || "Other tasks"}
          </h3>
        )}
        {filtered ? (
          <Cards tasks={group.tasks} {...rules} />
        ) : (
          <SortableGroup group={group} label={names ? `To do in ${names}` : "To do"} pathOf={rules.pathOf} />
        )}
      </div>
    );
  });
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

interface Props {
  boards: ProjectBoard[];
  pathOf: CardRules["pathOf"];
  /** Some tasks are hidden. Then nothing changes places, because nobody would see where a task goes. */
  filtered?: boolean;
  /** Only some of the projects are here, so an empty column says nothing about the others. */
  someProjects?: boolean;
}

/** The tasks of one project or of several, in a column for each status. */
export function Columns({ boards, pathOf, filtered = false, someProjects = false }: Props) {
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
  // A paused task, and one that the user has, is in the middle of its work, so it stays where it was.
  const columnOf = (task: Task) => (task.status === "paused" || task.status === "with_you" ? "in_progress" : task.status);
  const tasks = boards.flatMap(({ board }) => board.tasks);
  const box = useRef<HTMLDivElement>(null);
  const rules = { pathOf, over: boards.flatMap(({ board }) => board.over_estimate) };
  const inColumn = (status: TaskStatus) => tasks.filter((t) => columnOf(t) === status);
  const quiet = (text: string) => <p className="py-2 text-xs text-fg3">{filtered ? "None match." : someProjects ? "None here." : text}</p>;
  return (
    // Wider than the window: only the board scrolls sideways.
    <Moves box={box} ids={tasks.map((t) => t.id)} order={filtered ? "filtered" : tasks.map((t) => columnOf(t) + t.id).join()}>
    <div ref={box} className="scroll pb-2">
      <div className="grid min-h-100" style={grid}>
        {columns.map(({ status, title, empty }) => {
          const own = inColumn(status);
          return (
            <Column key={status} status={status} title={title} count={own.length}>
              {own.length === 0 && quiet(empty)}
              {status === "todo" && <TodoCards boards={boards} filtered={filtered} {...rules} />}
              {status === "done" && <DoneCards tasks={own} {...rules} />}
              {status !== "todo" && status !== "done" && <Cards tasks={own} {...rules} />}
            </Column>
          );
        })}
        {rails.map(({ status, title, empty }) => {
          const own = inColumn(status);
          if (!isOpen(status)) {
            return <Rail key={status} status={status} title={title} count={own.length} focused={closed === status} onOpen={() => setOpen([...open, status])} />;
          }
          return (
            <Column key={status} status={status} title={title} count={own.length}>
              {own.length === 0 && quiet(empty)}
              <Cards tasks={own} {...rules} />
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
    </Moves>
  );
}
