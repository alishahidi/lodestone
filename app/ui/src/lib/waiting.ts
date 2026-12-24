import type { Permission, WaitingPlan, WorkItem, WorkNow } from "@/bindings";
import { plural } from "@/lib/format";

/** One thing that goes on only when the user does something. */
export type Waiting = { id: string; projectId: string; /** The key of its task, or its project. */ name: string } & (
  | { kind: "ask"; ask: Permission }
  | { kind: "task"; item: WorkItem }
  | { kind: "plan"; plan: WaitingPlan }
);

/** Everything that needs the user, the most urgent first. */
export function waitingIn({ asks, needs_you, plans }: WorkNow): Waiting[] {
  return [
    ...asks.map((ask): Waiting => ({ kind: "ask", id: `ask ${ask.id}`, projectId: ask.project_id, name: ask.task_key, ask })),
    ...needs_you.map((item): Waiting => ({ kind: "task", id: `task ${item.task.id}`, projectId: item.task.project_id, name: item.task.key, item })),
    ...plans.map((plan): Waiting => ({ kind: "plan", id: `plan ${plan.id}`, projectId: plan.id, name: plan.name, plan })),
  ];
}

/** "1 thing needs you", "3 things need you". */
export const needsWords = (count: number) => `${plural(count, "thing")} ${count === 1 ? "needs" : "need"} you`;

/** Most names in {@link whoNeedsYou}. */
const MOST_NAMES = 3;

/** The same with the names, for a screen reader: "2 things need you: BIL-5, web-app". */
export function whoNeedsYou(waiting: Waiting[]): string {
  if (waiting.length === 0) return "";
  const names = waiting.slice(0, MOST_NAMES).map((w) => w.name);
  const more = waiting.length - names.length;
  return `${needsWords(waiting.length)}: ${names.join(", ")}${more > 0 ? ` and ${more} more` : ""}`;
}
