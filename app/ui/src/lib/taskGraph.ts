import type { CriticalPath, Task } from "@/bindings";
import type { MapEdge } from "./linkMap";
import { isOver } from "./tasks";

/** A line from a task to one that waits for it. */
export interface TaskEdge extends MapEdge {
  arrows: { from: boolean; to: boolean };
  /** Whether it is a step of the critical path. */
  isCritical: boolean;
}

/** The tasks that say something about what is left: those that are not over, and what they needed. All when nothing is left. */
export function relevantTasks(tasks: Task[]): Task[] {
  const open = tasks.filter((t) => !isOver(t));
  if (open.length === 0) return tasks;
  const needed = new Set(open.flatMap((t) => t.depends_on));
  return tasks.filter((t) => !isOver(t) || needed.has(t.id));
}

/** Everything that each task needs, also through others. */
function allNeeds(tasks: Task[]): Map<string, Set<string>> {
  const direct = new Map(tasks.map((t) => [t.id, t.depends_on]));
  return new Map(
    tasks.map((t) => {
      const seen = new Set<string>();
      const next = [...t.depends_on];
      for (let id = next.pop(); id !== undefined; id = next.pop()) {
        if (seen.has(id)) continue;
        seen.add(id);
        next.push(...(direct.get(id) ?? []));
      }
      return [t.id, seen];
    }),
  );
}

/**
 * The lines between these tasks. When C waits for B and B for A, there is no line from A to C: it would say nothing new.
 * A step of the critical path where only the milestone before is waited for is dashed.
 */
export function edgesOf(tasks: Task[], path: CriticalPath["tasks"]): TaskEdge[] {
  const shown = new Set(tasks.map((t) => t.id));
  const needs = allNeeds(tasks);
  const steps = new Set(path.slice(1).map((to, i) => `${path[i]} ${to}`));
  const edge = (from: string, to: string, isFound: boolean): TaskEdge => ({
    from, to, isFound, label: "", arrows: { from: false, to: true }, isCritical: steps.has(`${from} ${to}`),
  });
  const lines = tasks.flatMap((task) => {
    const own = [...new Set(task.depends_on)].filter((id) => shown.has(id) && id !== task.id);
    const isShort = (id: string) => !own.some((other) => other !== id && needs.get(other)?.has(id) && !needs.get(id)?.has(other));
    return own.filter((id) => isShort(id) || steps.has(`${id} ${task.id}`)).map((id) => edge(id, task.id, false));
  });
  const known = new Set(lines.map((l) => `${l.from} ${l.to}`));
  const waits = path.slice(1).flatMap((to, i) => {
    const from = path[i]!;
    return known.has(`${from} ${to}`) || !shown.has(from) || !shown.has(to) ? [] : [edge(from, to, true)];
  });
  return [...lines, ...waits];
}
