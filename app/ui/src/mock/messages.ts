/** What projects tell each other, in the browser's stand-in. */
import type { LinkedTask, MessageState, Project, ProjectMessage, Task, TaskMessage } from "@/bindings";
import { err } from "./library";

type Args = Record<string, unknown>;

/** A message as it is kept. How far it is follows from the tasks around it. */
interface KeptMessage extends Omit<ProjectMessage, "state" | "on_its_way"> {
  dismissed: boolean;
  /** What the user passed on with it, and to which task. It is told when that is read. */
  passed: { task: LinkedTask; said: TaskMessage }[];
}

/** What the messages need to know of the rest. */
export interface AroundMessages {
  messages: KeptMessage[];
  projects: Project[];
  tasksOf: (projectId: string) => Task[];
  /** Says something to the session of a task. */
  say: (taskId: string, text: string) => TaskMessage;
}

const HOUR = 3_600_000;

/** [from, its task, the title of that, to, the words, hours ago, whether its task is done, the task that read it] */
const examples: [string, number, string, string, string, number, boolean, number?][] = [
  ["shared-lib", 9, "Count money in minor units", "billing-api", "amount became amountMinor in Money and InvoiceLine. It is a whole number of minor units: 12.50 EUR is 1250.\nMoney.fromMajor() still takes the old numbers.", 0.5, true],
  ["billing-api", 32, "Add idempotency keys to POST /invoices", "web-app", "POST /invoices answers 409 when a key comes back with another body.", 0.2, false],
  ["shared-lib", 8, "Export the formatter", "billing-api", "Money.format is now exported.", 26, true, 31],
];

const prefixOf = (name: string) => name.slice(0, 3).toUpperCase();

/** One message that waits, one that is held, and one that was read. */
export function seedMessages(projects: Project[]): KeptMessage[] {
  const named = (name: string) => projects.find((p) => p.name === name);
  const task = (project: Project, number: number, title: string, status: Task["status"]): LinkedTask => ({
    id: `task-${number}`, project_id: project.id, key: `${prefixOf(project.name)}-${number}`, title, status,
  });
  return examples.flatMap(([from, number, title, to, text, hours, isDone, reader], i): KeptMessage[] => {
    const [sender, receiver] = [named(from), named(to)];
    if (!sender || !receiver) return [];
    return [{
      id: `ms${i + 1}`, to_id: receiver.id, text, sent_at: Date.now() - hours * HOUR, dismissed: false, passed: [],
      from: task(sender, number, title, isDone ? "done" : "in_progress"),
      readers: reader ? [task(receiver, reader, "Add ledger audit columns", "done")] : [],
    }];
  });
}

/** The same rule as in the backend. */
function stateOf({ from, readers, dismissed }: Pick<KeptMessage, "from" | "readers" | "dismissed">): MessageState {
  if (readers.some((t) => t.status === "done")) return "read";
  if (dismissed || from.status === "skipped") return "dismissed";
  return from.status === "done" ? "waiting" : "held";
}

/** Answers the `message_*` commands. */
export function handleMessages({ messages, projects, tasksOf, say }: AroundMessages, cmd: string, a: Args): unknown {
  const here = (id: string) => projects.find((p) => p.id === id);
  const now = (task: LinkedTask): LinkedTask => ({ ...task, status: tasksOf(task.project_id).find((t) => t.key === task.key)?.status ?? task.status });
  const shown = ({ dismissed, passed, ...m }: KeptMessage): ProjectMessage => {
    const heard = passed.filter((p) => p.said.heard_at).map((p) => p.task);
    const [from, readers] = [now(m.from), [...m.readers, ...heard].map(now)];
    const on_its_way = passed.filter((p) => !p.said.heard_at).map((p) => now(p.task)).filter((t) => t.status !== "done" && t.status !== "skipped");
    return { ...m, from, readers, on_its_way, state: stateOf({ from, readers, dismissed }) };
  };
  if (cmd === "message_list") {
    const own = messages.filter((m) => here(m.to_id)?.workspace_id === a.workspaceId && here(m.from.project_id));
    return own.map(shown).sort((x, y) => y.sent_at - x.sent_at);
  }
  const message = messages.find((m) => m.id === a.id);
  if (!message) throw err("not_found", "That message no longer exists.");
  switch (cmd) {
    case "message_dismiss":
      if (shown(message).state === "read") throw err("invalid", "This message was read already.");
      message.dismissed = true;
      return shown(message);
    case "message_tell_again":
      message.dismissed = false;
      message.readers = message.readers.filter((t) => now(t).status !== "done");
      message.passed = message.passed.filter((p) => now(p.task).status !== "done");
      return shown(message);
    case "message_send_now": {
      const task = tasksOf(message.to_id).find((t) => t.id === a.taskId);
      if (!task) throw err("not_ready", "This message is not for the project of that task.");
      if ([...message.readers, ...message.passed.map((p) => p.task)].some((t) => t.id === task.id)) throw err("not_ready", `${task.key} was told this already.`);
      const from = here(message.from.project_id)?.name;
      const said = say(task.id, `The linked project ${from} wrote this in its task ${message.from.key}, and I pass it on to you:\n\n${message.text}`);
      message.passed.push({ task: { id: task.id, project_id: task.project_id, key: task.key, title: task.title, status: task.status }, said });
      return said;
    }
    default:
      throw err("internal", `The browser stand-in does not know ${cmd}.`);
  }
}
