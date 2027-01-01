import type { TodayUse, WalkView, WorkNow } from "@/bindings";
import type { Status } from "@/components/Status";
import { formatAge, formatPercent } from "@/lib/format";
import { taskPath } from "@/lib/tasks";
import { walksWaiting } from "@/lib/waiting";
import { requestPath, titleOf } from "@/lib/walks";

/** Something that happened and that the user may want to know. */
export interface Notice {
  /** The same thing has the same id, and a new state of it a new one, so that it counts as new again. */
  id: string;
  status: Status;
  text: string;
  note: string;
  to: string;
  /** Missing when it goes on. */
  at: number | null;
}

/** What a workspace's work has to say. `workspace` is its name where there are several. */
export function noticesOf({ asks, plans, needs_you, commits }: WorkNow, workspace: string | null): Notice[] {
  const where = (project: string) => (workspace ? `${workspace}, ${project}` : project);
  const plain = (title: string) => title.replaceAll("`", "");
  return [
    ...asks.map((a): Notice => ({
      id: `ask ${a.id}`,
      status: "needs_human",
      text: a.tool === "Bash" ? `${a.task_key} asks to run ${a.what}` : `${a.task_key} asks to use ${a.tool}`,
      note: where(a.project),
      to: taskPath({ id: a.task_id, project_id: a.project_id }),
      at: a.asked_at,
    })),
    ...plans.map((p): Notice => ({ id: `plan ${p.id} ${p.since}`, status: "awaiting_approval", text: "A plan waits for your approval", note: where(p.name), to: `/p/${p.id}/plan`, at: p.since })),
    ...needs_you.map(({ task, project }): Notice => ({
      id: `need ${task.id} ${task.updated_at}`,
      status: task.status,
      text: `${task.key} needs you: ${task.status_reason ?? plain(task.title)}`,
      note: where(project),
      to: taskPath(task),
      at: task.updated_at,
    })),
    ...commits.map(({ task, project }): Notice => ({ id: `done ${task.id} ${task.updated_at}`, status: "done", text: `${task.key} is done: ${plain(task.title)}`, note: where(project), to: taskPath(task), at: task.updated_at })),
  ];
}

/** The talks that wait for an answer. */
export const noticesOfWalks = (walks: WalkView[], workspace: string | null): Notice[] =>
  walksWaiting(walks).map((v) => ({ id: `walk ${v.walk.id} ${v.walk.updated_at}`, status: "needs_human", text: `This waits for you: ${titleOf(v.walk.request)}`, note: workspace ?? "", to: requestPath(v), at: v.walk.updated_at }));

/** Says that today's limit is near or reached. Once for each day and level. */
export function budgetNotice(today: TodayUse | undefined, workspaceId: string | null, now: number): Notice[] {
  const limit = today?.limit;
  if (!limit || limit.level === "open" || !workspaceId) return [];
  const effect = { warn: "New runs may use a cheaper model", pause: "Nothing new starts", stop: "Runs are stopped, and nothing starts" }[limit.level];
  return [
    {
      id: `budget ${limit.level} ${new Date(now).toDateString()}`,
      status: "blocked",
      text: `${formatPercent(limit.percent)} of today's budget is used`,
      note: effect,
      to: `/w/${workspaceId}/budget`,
      at: null,
    },
  ];
}

/** What waits for the user first, then what is only news. In each the newest first. */
export function inOrder(notices: Notice[]): Notice[] {
  const news = (n: Notice) => Number(n.status === "done");
  return notices.toSorted((a, b) => news(a) - news(b) || (b.at ?? Infinity) - (a.at ?? Infinity) || 0);
}

export const noteOf = ({ note, at }: Notice, now: number) => {
  const age = at === null ? null : formatAge(at, now);
  return [note, age && (age === "now" ? "just now" : /^\d+ /.test(age) ? `${age} ago` : age)].filter(Boolean).join(", ");
};
