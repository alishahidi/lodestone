import type { Permission, WaitingPlan, WalkView, WorkItem, WorkNow } from "@/bindings";
import { plural } from "@/lib/format";
import { titleOf } from "@/lib/walks";

/** One thing that goes on only when the user does something. */
export type Waiting = { id: string; projectId: string; /** The key of its task, or its project. */ name: string } & (
  | { kind: "ask"; ask: Permission }
  | { kind: "task"; item: WorkItem }
  | { kind: "plan"; plan: WaitingPlan }
  | { kind: "walk"; view: WalkView }
);

/** The requests that go on only when the user does something. */
export const walksWaiting = (walks: WalkView[]) => walks.filter((v) => v.walk.state === "needs_you");

/** Everything that needs the user, the most urgent first. */
export function waitingIn({ asks, needs_you, plans }: WorkNow, walks: WalkView[] = []): Waiting[] {
  return [
    ...asks.map((ask): Waiting => ({ kind: "ask", id: `ask ${ask.id}`, projectId: ask.project_id, name: ask.task_key, ask })),
    ...needs_you.map((item): Waiting => ({ kind: "task", id: `task ${item.task.id}`, projectId: item.task.project_id, name: item.task.key, item })),
    ...plans.map((plan): Waiting => ({ kind: "plan", id: `plan ${plan.id}`, projectId: plan.id, name: plan.name, plan })),
    ...walksWaiting(walks).map((view): Waiting => ({ kind: "walk", id: `walk ${view.walk.id}`, projectId: view.walk.project_id, name: titleOf(view.walk.request), view })),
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
