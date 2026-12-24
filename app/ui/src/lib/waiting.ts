import type { FinishedPlan, Permission, WaitingPlan, WorkItem, WorkNow } from "@/bindings";
import { plural } from "@/lib/format";
import { taskPath } from "@/lib/tasks";

/** One thing that goes on only when the user does something. */
export type Waiting = { id: string; projectId: string; /** The key of its task, or its project. */ name: string } & (
  | { kind: "ask"; ask: Permission }
  | { kind: "task"; item: WorkItem }
  | { kind: "plan"; plan: WaitingPlan }
  | { kind: "finished"; plan: FinishedPlan }
);

/** Names a finished plan as it is now. When more of its tasks are over, it is another one. */
export const finishedId = ({ project_id, branch, since }: FinishedPlan) => `${project_id} ${branch} ${since}`;

/** Where a finished plan is shown. A request of its own has no plan to look at, but a task. */
export const finishedPath = ({ project_id, request_id }: FinishedPlan) => (request_id ? taskPath({ id: request_id, project_id }) : `/p/${project_id}/plan`);

/** Everything that needs the user, the most urgent first. `later` holds the finished plans for which they said "Not now". */
export function waitingIn({ asks, needs_you, plans, finished }: WorkNow, later: string[]): Waiting[] {
  return [
    ...asks.map((ask): Waiting => ({ kind: "ask", id: `ask ${ask.id}`, projectId: ask.project_id, name: ask.task_key, ask })),
    ...needs_you.map((item): Waiting => ({ kind: "task", id: `task ${item.task.id}`, projectId: item.task.project_id, name: item.task.key, item })),
    ...plans.map((plan): Waiting => ({ kind: "plan", id: `plan ${plan.id}`, projectId: plan.id, name: plan.name, plan })),
    ...finished
      .filter((plan) => !later.includes(finishedId(plan)))
      .map((plan): Waiting => ({ kind: "finished", id: `finished ${finishedId(plan)}`, projectId: plan.project_id, name: plan.project, plan })),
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
