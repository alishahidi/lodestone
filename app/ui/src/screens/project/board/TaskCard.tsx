import { Link } from "react-router";
import type { Task } from "@/bindings";
import { MarkdownLine } from "@/components/Markdown";
import { StatusLabel } from "@/components/Status";
import { formatAge, plural } from "@/lib/format";
import { inFolder, isActive, isAnswer, needsPerson } from "@/lib/tasks";
import { useTaskRuns } from "@/stores/tasks";
import { Elapsed } from "../plan/Progress";
import { useTaskMenu } from "../task/taskMenu";

/** "M, api, db". */
const kind = (task: Task) => [task.size.toUpperCase(), ...task.tags].join(", ");

const stepWord = { preparing: "preparing", working: "working", checking: "checking" };

/** How the work on it goes. */
function Working({ task }: { task: Task }) {
  const run = useTaskRuns((s) => s.runs[task.id]);
  return (
    <span className="flex min-w-0 flex-col text-xs">
      <span className="flex min-w-0 gap-2">
        <span>attempt {run?.attempt ?? task.attempts + 1}</span>
        {run && <span className="ml-auto text-fg2">{stepWord[run.step]}</span>}
      </span>
      <Elapsed run={run} className="truncate text-fg3" />
    </span>
  );
}

/** What became of it, in one line. */
function Outcome({ task }: { task: Task }) {
  if (task.status === "done") {
    const parts = [isAnswer(task) ? "answered" : task.commit_sha && inFolder, task.attempts > 0 && plural(task.attempts, "attempt")].filter(Boolean);
    return parts.length > 0 && <span className="text-xs text-fg3">{parts.join(", ")}</span>;
  }
  if (task.status === "paused" || task.status === "with_you") return <StatusLabel status={task.status} className="text-xs" />;
  if (!needsPerson(task)) return null;
  const age = formatAge(task.updated_at);
  return <span className="text-xs text-human">{age === "now" ? "Waiting for you" : `Waiting ${age}`}</span>;
}

interface Props {
  task: Task;
  /** The address that opens it. */
  to: string;
  /** It used far more than planned. */
  overEstimate?: boolean;
  describedBy?: string;
}

/** A task on the board. */
export function TaskCard({ task, to, overEstimate, describedBy }: Props) {
  // "**" is every file, as in a request: that tells the reader nothing.
  const scope = task.scope_paths.filter((p) => p !== "**").join(", ");
  const menu = useTaskMenu();
  return (
    <Link {...menu(task, to)} className="task" to={to} aria-describedby={describedBy} aria-keyshortcuts={describedBy && "Alt+ArrowUp Alt+ArrowDown"}>
      <span className="flex min-w-0 items-center gap-2">
        <b className="shrink-0">{task.key}</b>
        <span dir="auto" className="ml-auto truncate text-xs text-fg3">{kind(task)}</span>
      </span>
      <span dir="auto" className="clamp [overflow-wrap:anywhere]"><MarkdownLine text={task.title} /></span>
      {scope && (
        <span dir="auto" className="block truncate text-xs text-fg3" title={scope}>
          {scope}
        </span>
      )}
      {isActive(task) ? <Working task={task} /> : <Outcome task={task} />}
      {overEstimate && <span className="text-xs text-blocked">Far over its estimate</span>}
    </Link>
  );
}
