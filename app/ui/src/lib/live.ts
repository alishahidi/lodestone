import type { EndedTask, WorkItem } from "@/bindings";

/** One end of a task. When it is tried again and ends again, that is another one. */
export const endOf = ({ item, ended_at }: EndedTask) => `${item.task.id} ${ended_at}`;

/** Most tasks that Live shows again when nothing runs. */
const MOST_LAST = 6;

interface What {
  /** Tasks that ended, the newest first. */
  ended: EndedTask[];
  /** The ends whose panes the user closed. */
  closed: ReadonlySet<string>;
  /** The ends that the user saw before Live was opened. */
  seen: ReadonlySet<string>;
  /** The ends that Live showed since then. They stay until they are closed. */
  shown: ReadonlySet<string>;
  /** Tasks that have a pane anyway. */
  active: ReadonlySet<string>;
  /** Nothing runs or is paused, and nothing starts by itself. */
  isQuiet: boolean;
}

/** The ended tasks that have a pane: what the user did not see yet, and when it is quiet also what they saw. */
export function endedPanes({ ended, closed, seen, shown, active, isQuiet }: What): EndedTask[] {
  const open = ended.filter((e) => !closed.has(endOf(e)) && !active.has(e.item.task.id));
  const isNew = (e: EndedTask) => !seen.has(endOf(e)) || shown.has(endOf(e));
  let room = isQuiet ? MOST_LAST - open.filter(isNew).length : 0;
  return open.filter((e) => isNew(e) || room-- > 0);
}

const byPlace = (a: WorkItem, b: WorkItem) => a.project.localeCompare(b.project) || a.task.order - b.task.order;

/**
 * The order of the panes, as task ids. A pane that has a place keeps it, whatever happens to its task. A task that runs
 * comes before those that ended, and one that ended goes to the end. `before` can name tasks that have no pane now.
 */
export function placePanes(before: string[], active: WorkItem[], ended: WorkItem[]): string[] {
  const order = [...before];
  const running = new Map(active.map((i) => [i.task.id, i]));
  const over = new Set(ended.map((i) => i.task.id));
  for (const item of active.toSorted(byPlace)) {
    if (order.includes(item.task.id)) continue;
    const at = order.findIndex((id) => {
      const other = running.get(id);
      return over.has(id) || (other !== undefined && byPlace(other, item) > 0);
    });
    order.splice(at < 0 ? order.length : at, 0, item.task.id);
  }
  return [...order, ...[...over].filter((id) => !order.includes(id))];
}
