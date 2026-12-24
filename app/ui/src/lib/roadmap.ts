import type { PlannedTask, Roadmap } from "@/bindings";

const tasksOf = (roadmap: Roadmap) => roadmap.milestones.flatMap((m) => m.tasks);

/** An empty task for a plan, with a name that no other task of it has. */
export function newTask(roadmap: Roadmap): PlannedTask {
  const taken = tasksOf(roadmap).map((t) => Number(/^T(\d+)$/.exec(t.id)?.[1] ?? 0));
  return { ...emptyTask, id: `T${Math.max(0, ...taken) + 1}` };
}

/** A task that says nothing yet. */
export const emptyTask: PlannedTask = {
  id: "new",
  title: "",
  description: "",
  tags: [],
  size: "s",
  scope_paths: [],
  context_files: [],
  acceptance_criteria: [],
  depends_on: [],
  token_estimate: 50_000,
};

/** The plan with this task in place of the one with its id, or as the last one of the milestone. */
export function withTask(roadmap: Roadmap, milestone: number, task: PlannedTask): Roadmap {
  const isThere = tasksOf(roadmap).some((t) => t.id === task.id);
  return {
    ...roadmap,
    milestones: roadmap.milestones.map((m, i) => ({
      ...m,
      tasks: isThere ? m.tasks.map((t) => (t.id === task.id ? task : t)) : i === milestone ? [...m.tasks, task] : m.tasks,
    })),
  };
}

/** The plan without a task. Nothing waits for it any more, and a milestone without tasks goes too. */
export function withoutTask(roadmap: Roadmap, id: string): Roadmap {
  const milestones = roadmap.milestones.map((m) => ({
    ...m,
    tasks: m.tasks.filter((t) => t.id !== id).map((t) => ({ ...t, depends_on: t.depends_on.filter((d) => d !== id) })),
  }));
  return { ...roadmap, milestones: milestones.filter((m) => m.tasks.length > 0) };
}

/** The plan with a task one place earlier or later in its milestone. */
export function movedTask(roadmap: Roadmap, id: string, by: 1 | -1): Roadmap {
  return {
    ...roadmap,
    milestones: roadmap.milestones.map((m) => {
      const from = m.tasks.findIndex((t) => t.id === id);
      const tasks = [...m.tasks];
      const [task] = from < 0 || !m.tasks[from + by] ? [] : tasks.splice(from, 1);
      if (task) tasks.splice(from + by, 0, task);
      return { ...m, tasks };
    }),
  };
}
